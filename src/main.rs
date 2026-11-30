//! CLI de démo (V1). Le binaire importe la library du même projet
//! (nom du package avec `-` remplacé par `_`).

use praesia_lite::engine::PaymentEngine;

fn main() {
    // `let mut` : en Rust tout est immuable par défaut (≈ `const` partout).
    // Il faut demander explicitement la mutabilité.
    let mut _engine = PaymentEngine::new();

    // TODO(toi), une fois les tests verts :
    // 1. créer un compte "acc-1" avec "100.00".parse::<Money>()
    // 2. créer des mandats Amazon (50 €) et Scierie Dupont (80 €)
    // 3. rejouer quelques PaymentRequest (OK, pile au plafond, hors plafond,
    //    destinataire inconnu, montant 0, compte inconnu)
    // 4. afficher chaque décision avec un `match` exhaustif
    // 5. afficher l'historique en JSON : serde_json::to_string_pretty(&engine)
    println!("praesia-lite : CLI à venir");
}
