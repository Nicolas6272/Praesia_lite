//! Le moteur. Trois niveaux, du plus pur au plus "effet de bord" :
//!
//! 1. `authorize(&Account, Option<&Mandate>, &PaymentRequest) -> Decision`
//!    PURE : ne lit que des références partagées `&` (lecture seule).
//!    Le compilateur garantit qu'elle ne PEUT PAS modifier le solde.
//!
//! 2. `debit(&mut Account, Money)` : la SEULE fonction qui touche au solde.
//!    `&mut` = emprunt exclusif en écriture. Pendant cet emprunt, personne
//!    d'autre ne peut lire ni écrire ce compte (vérifié à la compilation).
//!
//! 3. `PaymentEngine::request_payment` : orchestre (trouver le compte,
//!    le mandat, appeler authorize, débiter si Approved, écrire l'historique).
//!
//! TS n'a pas d'équivalent à `&` vs `&mut` : `Readonly<Account>` est une
//! promesse de surface, contournable par un cast. Ici, c'est vérifié.

use crate::model::{
    Account, AccountId, Decision, DeclineReason, HistoryEntry, Mandate, PaymentError,
    PaymentRequest,
};
use crate::money::Money;
use serde::{Deserialize, Serialize};

/// Règles, dans cet ordre (figé par les tests) :
/// 1. montant à 0                          → Declined(InvalidAmount)
/// 2. pas de mandat valable pour ce couple → Declined(RecipientNotAllowed)
/// 3. montant > plafond                    → Declined(AmountOverLimit)
/// 4. montant > solde                      → Declined(InsufficientFunds)
/// 5. sinon                                → Approved
///
/// Le montant invalide passe en premier : une demande mal formée n'a pas à
/// être évaluée contre les mandats.
pub fn authorize(
    account: &Account,
    mandate: Option<&Mandate>,
    request: &PaymentRequest,
) -> Decision {
    if request.amount.is_zero() {
        return Decision::Declined(DeclineReason::InvalidAmount);
    }

    // `Option<&Mandate>` remplace `Mandate | null`. Le `match` nous force à
    // traiter `None`. Le garde `if` vérifie en plus que le mandat fourni
    // concerne bien CE compte et CE destinataire : `authorize` ne fait pas
    // confiance à l'appelant.
    let mandate = match mandate {
        Some(m) if m.account_id == account.id && m.recipient == request.recipient => m,
        _ => return Decision::Declined(DeclineReason::RecipientNotAllowed),
    };

    // `Money` dérive `PartialOrd` : `>` compare les centimes.
    if request.amount > mandate.max_per_payment {
        return Decision::Declined(DeclineReason::AmountOverLimit);
    }

    if request.amount > account.balance {
        return Decision::Declined(DeclineReason::InsufficientFunds);
    }

    Decision::Approved
}

/// Retire `amount` du solde. Renvoie `Err(PaymentError::Overdraft)` si le
/// solde est insuffisant (filet de sécurité : `authorize` aurait dû refuser).
/// En cas d'erreur, le solde n'est PAS modifié.
pub fn debit(account: &mut Account, amount: Money) -> Result<(), PaymentError> {
    // checked_sub → Option<Money> ; ok_or → Result<Money, PaymentError> ;
    // `?` → return Err(...) tout de suite si besoin, sinon la valeur.
    account.balance = account
        .balance
        .checked_sub(amount)
        .ok_or(PaymentError::Overdraft)?;
    Ok(())
}

/// L'état en mémoire. En V2 il sera partagé par Axum et sauvegardé en JSON
/// (d'où `Serialize, Deserialize`).
///
/// `Vec<T>` ≈ `T[]`. On garde des Vec simples pour le POC ; un
/// `HashMap<AccountId, Account>` (≈ `Map<AccountId, Account>`) serait
/// l'étape suivante.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct PaymentEngine {
    pub accounts: Vec<Account>,
    pub mandates: Vec<Mandate>,
    pub history: Vec<HistoryEntry>,
}

impl PaymentEngine {
    /// ≈ `constructor()`. `Self::default()` vient de `#[derive(Default)]`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Crée un compte. Refuse un id déjà utilisé.
    pub fn create_account(
        &mut self,
        id: AccountId,
        initial_balance: Money,
    ) -> Result<(), PaymentError> {
        if self.find_account(&id).is_some() {
            return Err(PaymentError::AccountAlreadyExists(id));
        }
        self.accounts.push(Account {
            id,
            balance: initial_balance,
        });
        Ok(())
    }

    /// Ajoute un mandat. Refuse un mandat sur un compte inexistant ou un id déjà pris.
    pub fn create_mandate(&mut self, mandate: Mandate) -> Result<(), PaymentError> {
        if self.find_account(&mandate.account_id).is_none() {
            return Err(PaymentError::AccountNotFound(mandate.account_id));
        }
        if self.mandates.iter().any(|m| m.id == mandate.id) {
            return Err(PaymentError::MandateAlreadyExists(mandate.id));
        }
        self.mandates.push(mandate);
        Ok(())
    }

    /// Renvoie `None` si le compte n'existe pas. ≈ `Money | undefined`.
    pub fn get_balance(&self, id: &AccountId) -> Option<Money> {
        self.find_account(id).map(|account| account.balance)
    }

    /// Le point d'entrée métier.
    ///
    /// - compte inconnu → `Err(AccountNotFound)`, et RIEN dans l'historique :
    ///   ce n'est pas une décision, la demande n'a pas pu être évaluée.
    /// - sinon : `authorize`, `debit` si Approved, une ligne d'historique
    ///   (approuvée OU refusée), et `Ok(decision)`.
    ///
    /// `request` est pris par valeur (pas `&`) : le moteur en devient
    /// propriétaire et le range dans l'historique sans le copier.
    pub fn request_payment(&mut self, request: PaymentRequest) -> Result<Decision, PaymentError> {
        // Emprunt EXCLUSIF (&mut) d'un élément de `self.accounts`…
        let account = self
            .accounts
            .iter_mut()
            .find(|a| a.id == request.account_id)
            .ok_or_else(|| PaymentError::AccountNotFound(request.account_id.clone()))?;

        // …et emprunt PARTAGÉ (&) d'un élément de `self.mandates`, en même
        // temps. Le borrow checker l'accepte car ce sont deux champs
        // distincts de `self`. (Appeler une méthode `&self` ici serait refusé :
        // elle emprunterait tout `self`, y compris `accounts`.)
        let mandate = self
            .mandates
            .iter()
            .find(|m| m.account_id == request.account_id && m.recipient == request.recipient);

        // `account` est un `&mut Account` ; Rust le "ré-emprunte" en `&Account`
        // pour `authorize`, qui ne peut donc rien modifier.
        let decision = authorize(account, mandate, &request);

        if decision == Decision::Approved {
            debit(account, request.amount)?;
        }

        let seq = self.history.len() as u64 + 1;
        self.history.push(HistoryEntry {
            seq,
            request,
            decision,
        });

        Ok(decision)
    }

    pub fn get_account(&self, id: &AccountId) -> Option<&Account> {
        self.find_account(id)
    }

    pub fn get_history(&self) -> &[HistoryEntry] {
        // `&[T]` = slice : vue en lecture seule sur un Vec. ≈ `ReadonlyArray<T>`.
        &self.history
    }

    fn find_account(&self, id: &AccountId) -> Option<&Account> {
        self.accounts.iter().find(|a| &a.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MandateId;

    // --- fixtures (≈ beforeEach / factories) --------------------------------
    // Compte "acc-1", mandat Amazon. Les montants sont en centimes.

    fn account(balance_cents: u64) -> Account {
        Account {
            id: AccountId("acc-1".into()), // `.into()` : &str → String
            balance: Money::from_cents(balance_cents),
        }
    }

    fn amazon_mandate(max_cents: u64) -> Mandate {
        Mandate {
            id: MandateId("mdt-1".into()),
            account_id: AccountId("acc-1".into()),
            recipient: "Amazon".into(),
            max_per_payment: Money::from_cents(max_cents),
        }
    }

    fn request(recipient: &str, amount_cents: u64) -> PaymentRequest {
        PaymentRequest {
            account_id: AccountId("acc-1".into()),
            recipient: recipient.into(),
            amount: Money::from_cents(amount_cents),
            reason: "test".into(),
        }
    }

    /// Moteur prêt à l'emploi : acc-1 à 100 €, mandat Amazon à 50 €.
    fn engine() -> PaymentEngine {
        let mut engine = PaymentEngine::new();
        engine
            .create_account(AccountId("acc-1".into()), Money::from_cents(10_000))
            .unwrap();
        engine.create_mandate(amazon_mandate(5_000)).unwrap();
        engine
    }

    fn declined(reason: DeclineReason) -> Decision {
        Decision::Declined(reason)
    }

    // --- authorize : un test par règle ---------------------------------------

    #[test]
    fn approves_valid_payment() {
        let decision = authorize(
            &account(10_000),
            Some(&amazon_mandate(5_000)),
            &request("Amazon", 3_000),
        );
        assert_eq!(decision, Decision::Approved);
    }

    #[test]
    fn approves_amount_exactly_at_limit() {
        // 50.00 € pile au plafond de 50.00 € → Approved (<=, pas <)
        let decision = authorize(
            &account(10_000),
            Some(&amazon_mandate(5_000)),
            &request("Amazon", 5_000),
        );
        assert_eq!(decision, Decision::Approved);
    }

    #[test]
    fn approves_amount_exactly_equal_to_balance() {
        let decision = authorize(
            &account(4_000),
            Some(&amazon_mandate(5_000)),
            &request("Amazon", 4_000),
        );
        assert_eq!(decision, Decision::Approved);
    }

    #[test]
    fn declines_when_no_mandate() {
        let decision = authorize(&account(10_000), None, &request("Amazon", 3_000));
        assert_eq!(decision, declined(DeclineReason::RecipientNotAllowed));
    }

    #[test]
    fn declines_when_mandate_is_for_another_recipient() {
        // on passe le mandat Amazon pour un paiement à la Scierie : authorize
        // ne fait pas confiance à l'appelant.
        let decision = authorize(
            &account(10_000),
            Some(&amazon_mandate(5_000)),
            &request("Scierie Dupont", 3_000),
        );
        assert_eq!(decision, declined(DeclineReason::RecipientNotAllowed));
    }

    #[test]
    fn declines_over_limit() {
        // 50.01 € pour un plafond de 50.00 €
        let decision = authorize(
            &account(10_000),
            Some(&amazon_mandate(5_000)),
            &request("Amazon", 5_001),
        );
        assert_eq!(decision, declined(DeclineReason::AmountOverLimit));
    }

    #[test]
    fn declines_insufficient_funds() {
        let decision = authorize(
            &account(2_000),
            Some(&amazon_mandate(5_000)),
            &request("Amazon", 3_000),
        );
        assert_eq!(decision, declined(DeclineReason::InsufficientFunds));
    }

    #[test]
    fn declines_zero_amount() {
        let decision = authorize(
            &account(10_000),
            Some(&amazon_mandate(5_000)),
            &request("Amazon", 0),
        );
        assert_eq!(decision, declined(DeclineReason::InvalidAmount));
    }

    #[test]
    fn zero_amount_is_checked_before_mandate() {
        // fige l'ordre des règles : 0 € sans mandat → InvalidAmount
        let decision = authorize(&account(10_000), None, &request("Inconnu", 0));
        assert_eq!(decision, declined(DeclineReason::InvalidAmount));
    }

    #[test]
    fn over_limit_is_checked_before_funds() {
        // 60 € : au-dessus du plafond (50) ET du solde (20) → AmountOverLimit
        let decision = authorize(
            &account(2_000),
            Some(&amazon_mandate(5_000)),
            &request("Amazon", 6_000),
        );
        assert_eq!(decision, declined(DeclineReason::AmountOverLimit));
    }

    // --- debit ---------------------------------------------------------------

    #[test]
    fn debit_reduces_balance() {
        let mut acc = account(10_000);
        assert_eq!(debit(&mut acc, Money::from_cents(3_000)), Ok(()));
        assert_eq!(acc.balance, Money::from_cents(7_000));
    }

    #[test]
    fn debit_refuses_overdraft() {
        let mut acc = account(1_000);
        assert_eq!(
            debit(&mut acc, Money::from_cents(3_000)),
            Err(PaymentError::Overdraft)
        );
        assert_eq!(acc.balance, Money::from_cents(1_000)); // inchangé
    }

    // --- PaymentEngine : orchestration + historique --------------------------

    #[test]
    fn unknown_account_is_an_error_not_a_decline() {
        let mut engine = engine();
        let mut req = request("Amazon", 1_000);
        req.account_id = AccountId("acc-404".into());

        let result = engine.request_payment(req);

        assert_eq!(
            result,
            Err(PaymentError::AccountNotFound(AccountId("acc-404".into())))
        );
        assert!(engine.get_history().is_empty()); // pas une décision → pas d'historique
    }

    #[test]
    fn approved_payment_debits_and_is_recorded() {
        let mut engine = engine();

        let result = engine.request_payment(request("Amazon", 3_000));

        assert_eq!(result, Ok(Decision::Approved));
        assert_eq!(
            engine.get_balance(&AccountId("acc-1".into())),
            Some(Money::from_cents(7_000))
        );
        let history = engine.get_history();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].seq, 1);
        assert_eq!(history[0].decision, Decision::Approved);
        assert_eq!(history[0].request.amount, Money::from_cents(3_000));
    }

    #[test]
    fn declined_payment_is_recorded_and_does_not_debit() {
        let mut engine = engine();

        let result = engine.request_payment(request("Amazon", 6_000));

        assert_eq!(result, Ok(declined(DeclineReason::AmountOverLimit)));
        assert_eq!(
            engine.get_balance(&AccountId("acc-1".into())),
            Some(Money::from_cents(10_000))
        );
        assert_eq!(engine.get_history().len(), 1);
        assert_eq!(
            engine.get_history()[0].decision,
            declined(DeclineReason::AmountOverLimit)
        );
    }

    #[test]
    fn successive_payments_drain_the_balance() {
        // 100 € de solde, 3 × 40 € : le 3e est refusé faute de fonds
        let mut engine = engine();
        assert_eq!(
            engine.request_payment(request("Amazon", 4_000)),
            Ok(Decision::Approved)
        );
        assert_eq!(
            engine.request_payment(request("Amazon", 4_000)),
            Ok(Decision::Approved)
        );
        assert_eq!(
            engine.request_payment(request("Amazon", 4_000)),
            Ok(declined(DeclineReason::InsufficientFunds))
        );
        assert_eq!(
            engine.get_balance(&AccountId("acc-1".into())),
            Some(Money::from_cents(2_000))
        );
        let seqs: Vec<u64> = engine.get_history().iter().map(|e| e.seq).collect();
        assert_eq!(seqs, vec![1, 2, 3]);
    }

    #[test]
    fn mandate_on_another_account_does_not_apply() {
        let mut engine = engine();
        engine
            .create_account(AccountId("acc-2".into()), Money::from_cents(10_000))
            .unwrap();
        engine
            .create_mandate(Mandate {
                id: MandateId("mdt-2".into()),
                account_id: AccountId("acc-2".into()),
                recipient: "Scierie Dupont".into(),
                max_per_payment: Money::from_cents(50_000),
            })
            .unwrap();

        // acc-1 n'a pas de mandat Scierie Dupont (c'est acc-2 qui l'a)
        let result = engine.request_payment(request("Scierie Dupont", 1_000));

        assert_eq!(result, Ok(declined(DeclineReason::RecipientNotAllowed)));
    }

    #[test]
    fn duplicate_account_is_rejected() {
        let mut engine = engine();
        let result = engine.create_account(AccountId("acc-1".into()), Money::from_cents(0));
        assert_eq!(
            result,
            Err(PaymentError::AccountAlreadyExists(AccountId(
                "acc-1".into()
            )))
        );
    }

    #[test]
    fn duplicate_mandate_id_is_rejected() {
        let mut engine = engine();
        let result = engine.create_mandate(amazon_mandate(1_000));
        assert_eq!(
            result,
            Err(PaymentError::MandateAlreadyExists(MandateId(
                "mdt-1".into()
            )))
        );
    }

    #[test]
    fn mandate_on_unknown_account_is_rejected() {
        let mut engine = PaymentEngine::new();
        let result = engine.create_mandate(amazon_mandate(5_000));
        assert_eq!(
            result,
            Err(PaymentError::AccountNotFound(AccountId("acc-1".into())))
        );
    }

    // --- serde ---------------------------------------------------------------

    #[test]
    fn engine_state_roundtrips_through_json() {
        let mut engine = engine();
        engine.request_payment(request("Amazon", 3_000)).unwrap();
        engine.request_payment(request("Amazon", 9_000)).unwrap();

        let json = serde_json::to_string(&engine).unwrap();
        let restored: PaymentEngine = serde_json::from_str(&json).unwrap();

        assert_eq!(restored.accounts, engine.accounts);
        assert_eq!(restored.mandates, engine.mandates);
        assert_eq!(restored.history, engine.history);
        assert!(json.contains(r#""decision":{"Declined":"AmountOverLimit"}"#));
    }
}
