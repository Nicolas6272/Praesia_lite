//! Les types du domaine. Aucune logique ici : uniquement des données.

use crate::money::Money; // `crate::` = racine de ce projet (≈ alias "@/")
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Identifiants : le pattern "newtype"
// ---------------------------------------------------------------------------
// TS : `type AccountId = string & { __brand: "AccountId" }` (branded type).
// En Rust c'est natif et gratuit à l'exécution : une struct à un champ.
// Résultat : impossible de passer un MandateId là où on attend un AccountId.
// `#[serde(transparent)]` → sérialisé en JSON comme une simple string.

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AccountId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MandateId(pub String);

// ---------------------------------------------------------------------------
// Entités
// ---------------------------------------------------------------------------
// `String` = chaîne possédée (allouée, modifiable) ; `&str` = vue empruntée.
// En TS il n'y a que `string` ; en Rust, une struct qui *stocke* du texte
// utilise `String` pour en être propriétaire.

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: AccountId,
    pub balance: Money,
}

/// "Sur ce compte, on peut payer ce destinataire jusqu'à X € par opération."
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mandate {
    pub id: MandateId,
    pub account_id: AccountId,
    pub recipient: String,
    pub max_per_payment: Money,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaymentRequest {
    pub account_id: AccountId,
    pub recipient: String,
    pub amount: Money,
    pub reason: String,
}

// ---------------------------------------------------------------------------
// Décision : un refus est un résultat MÉTIER normal, pas une erreur
// ---------------------------------------------------------------------------
// TS (union discriminée) :
//   type Decision = { kind: "Approved" } | { kind: "Declined"; reason: DeclineReason }
// Rust : un enum dont une variante porte une donnée. Le `match` sur un enum
// est EXHAUSTIF : ajoute une variante et chaque `match` qui l'oublie
// ne compile plus (en TS il faut l'astuce `assertNever`).

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeclineReason {
    RecipientNotAllowed,
    AmountOverLimit,
    InsufficientFunds,
    InvalidAmount,
}

impl DeclineReason {
    /// Explication lisible (CLI, API, agent IA). `match` exhaustif : une
    /// nouvelle variante ne compile pas tant qu'elle n'a pas son texte.
    pub fn explain(&self) -> &'static str {
        match self {
            DeclineReason::RecipientNotAllowed => "aucun mandat pour ce destinataire sur ce compte",
            DeclineReason::AmountOverLimit => {
                "montant au-dessus du plafond par opération du mandat"
            }
            DeclineReason::InsufficientFunds => "solde insuffisant",
            DeclineReason::InvalidAmount => "montant invalide (0)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Decision {
    Approved,
    Declined(DeclineReason),
}

// ---------------------------------------------------------------------------
// Erreur : la requête n'a pas pu être ÉVALUÉE (≠ refusée)
// ---------------------------------------------------------------------------
// Utilisée dans `Result<Decision, PaymentError>` :
//   Ok(Decision::Declined(..)) → "on a regardé, c'est non"
//   Err(PaymentError::..)      → "impossible de répondre" (compte inconnu…)

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaymentError {
    AccountNotFound(AccountId),
    AccountAlreadyExists(AccountId),
    MandateAlreadyExists(MandateId),
    /// Invariant violé : `debit` appelé sur un solde insuffisant.
    /// Ne devrait jamais arriver si `authorize` a été respecté.
    Overdraft,
}

// ---------------------------------------------------------------------------
// Historique
// ---------------------------------------------------------------------------

/// Une ligne d'audit : chaque demande évaluée, approuvée OU refusée.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub seq: u64, // numéro d'ordre croissant (pas d'horloge = tests déterministes)
    pub request: PaymentRequest,
    pub decision: Decision,
}
