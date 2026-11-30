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

/// Règles, dans l'ordre que TU choisis (et que les tests figent) :
/// - montant à 0            → Declined(InvalidAmount)
/// - pas de mandat (`None`) → Declined(RecipientNotAllowed)
/// - montant > plafond      → Declined(AmountOverLimit)
/// - montant > solde        → Declined(InsufficientFunds)
/// - sinon                  → Approved
///
/// `Option<&Mandate>` remplace `Mandate | null` : impossible d'accéder au
/// mandat sans avoir d'abord traité le cas `None` (`match`, `let Some(m) = ... else`).
pub fn authorize(account: &Account, mandate: Option<&Mandate>, request: &PaymentRequest) -> Decision {
    // TODO(toi)
    todo!()
}

/// Retire `amount` du solde. Renvoie `Err(PaymentError::Overdraft)` si le
/// solde est insuffisant (filet de sécurité : `authorize` aurait dû refuser).
/// Indice : `Money::checked_sub` + `.ok_or(...)` + `?`.
pub fn debit(account: &mut Account, amount: Money) -> Result<(), PaymentError> {
    // TODO(toi)
    todo!()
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

    pub fn create_account(&mut self, id: AccountId, initial_balance: Money) {
        // TODO(toi) : V1 simple ; plus tard : refuser un id déjà pris ?
        todo!()
    }

    pub fn create_mandate(&mut self, mandate: Mandate) {
        // TODO(toi)
        todo!()
    }

    /// Renvoie `None` si le compte n'existe pas. ≈ `Money | undefined`.
    pub fn get_balance(&self, id: &AccountId) -> Option<Money> {
        // TODO(toi) : `self.accounts.iter().find(...)` puis `.map(...)`
        todo!()
    }

    /// Le point d'entrée métier :
    /// - compte inconnu → `Err(PaymentError::AccountNotFound(..))`, rien dans l'historique ?
    ///   (à toi de trancher et de le documenter)
    /// - sinon : trouver le mandat (account_id + recipient) → `Option<&Mandate>`,
    ///   `authorize`, `debit` si Approved, pousser un `HistoryEntry`, renvoyer `Ok(decision)`.
    ///
    /// ⚠️ Tu vas rencontrer le borrow checker ici : tu ne peux pas garder un
    /// `&Mandate` (emprunt de `self.mandates`) ET prendre `&mut` sur un compte
    /// de `self.accounts` si tu passes par `&mut self` en entier. Indice :
    /// emprunter les champs séparément (`self.accounts.iter_mut()` vs
    /// `self.mandates.iter()`) — Rust sait que ce sont deux champs distincts.
    pub fn request_payment(&mut self, request: PaymentRequest) -> Result<Decision, PaymentError> {
        // TODO(toi)
        todo!()
    }

    pub fn get_history(&self) -> &[HistoryEntry] {
        // `&[T]` = slice : vue en lecture seule sur un Vec. ≈ `ReadonlyArray<T>`.
        &self.history
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MandateId;

    // --- fixtures (≈ beforeEach / factories) --------------------------------
    // Compte "acc-1" avec 100.00 €, mandat Amazon plafonné à 50.00 €.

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

    // --- authorize : un test par règle ---------------------------------------

    #[test]
    fn approves_valid_payment() {
        // 30 € vers Amazon, plafond 50 €, solde 100 € → Approved
        todo!()
    }

    #[test]
    fn approves_amount_exactly_at_limit() {
        // 50.00 € pile au plafond de 50.00 € → Approved (<=, pas <)
        todo!()
    }

    #[test]
    fn approves_amount_exactly_equal_to_balance() {
        // solde 40 €, plafond 50 €, montant 40 € → Approved
        todo!()
    }

    #[test]
    fn declines_when_no_mandate() {
        // authorize(&acc, None, &req) → Declined(RecipientNotAllowed)
        todo!()
    }

    #[test]
    fn declines_over_limit() {
        // 50.01 € pour un plafond de 50.00 € → Declined(AmountOverLimit)
        todo!()
    }

    #[test]
    fn declines_insufficient_funds() {
        // solde 20 €, plafond 50 €, montant 30 € → Declined(InsufficientFunds)
        todo!()
    }

    #[test]
    fn declines_zero_amount() {
        // 0 € → Declined(InvalidAmount)
        todo!()
    }

    // --- debit ---------------------------------------------------------------

    #[test]
    fn debit_reduces_balance() {
        todo!()
    }

    #[test]
    fn debit_refuses_overdraft() {
        // et le solde n'a pas bougé
        todo!()
    }

    // --- PaymentEngine : orchestration + historique --------------------------

    #[test]
    fn unknown_account_is_an_error_not_a_decline() {
        // request_payment sur "acc-404" → Err(PaymentError::AccountNotFound(..))
        todo!()
    }

    #[test]
    fn approved_payment_debits_and_is_recorded() {
        // solde diminué + 1 entrée Approved dans l'historique
        todo!()
    }

    #[test]
    fn declined_payment_is_recorded_and_does_not_debit() {
        // solde inchangé + 1 entrée Declined(reason) dans l'historique
        todo!()
    }

    #[test]
    fn mandate_on_another_account_does_not_apply() {
        // mandat Amazon sur "acc-2" ; paiement Amazon depuis "acc-1"
        // → Declined(RecipientNotAllowed)
        todo!()
    }
}
