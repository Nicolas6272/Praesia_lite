//! praesia-lite : moteur d'autorisation de paiements (EUR uniquement).
//!
//! `lib.rs` est la racine de la *library* : l'équivalent d'un `index.ts`
//! qui ré-exporte tes modules. `main.rs` (la CLI) l'importe via
//! `use praesia_lite::...` comme on importerait un package workspace.

pub mod api; // V2 : API HTTP Axum + sauvegarde JSON
pub mod engine; // authorize (pure), debit (&mut), PaymentEngine (état + historique)
pub mod model; // Account, Mandate, PaymentRequest, Decision, erreurs
pub mod money; // Money { cents: u64 } + parsing "49.99"
