//! CLI de démo (V1).
//!
//!   cargo run            → scénario de démo commenté
//!   cargo run -- --json  → idem, puis l'état complet en JSON (serde)

use praesia_lite::engine::PaymentEngine;
use praesia_lite::model::{
    AccountId, Decision, DeclineReason, Mandate, MandateId, PaymentError, PaymentRequest,
};
use praesia_lite::money::Money;

fn main() {
    let show_json = std::env::args().any(|arg| arg == "--json");

    // `let mut` : en Rust tout est immuable par défaut (≈ `const` partout).
    let mut engine = PaymentEngine::new();
    let acc = AccountId("acc-1".into());

    engine
        .create_account(acc.clone(), eur("100.00"))
        .expect("compte de démo");
    engine
        .create_mandate(mandate("mdt-amazon", &acc, "Amazon", "50.00"))
        .expect("mandat Amazon");
    engine
        .create_mandate(mandate("mdt-scierie", &acc, "Scierie Dupont", "80.00"))
        .expect("mandat Scierie");

    println!("Compte acc-1 : {}", eur("100.00"));
    println!("Mandats : Amazon ≤ 50.00 €/op, Scierie Dupont ≤ 80.00 €/op\n");

    let scenario = [
        ("acc-1", "Amazon", "30.00", "Câbles USB"),
        ("acc-1", "Amazon", "50.00", "Pile au plafond"),
        ("acc-1", "Amazon", "50.01", "1 centime au-dessus du plafond"),
        ("acc-1", "Leboncoin", "10.00", "Destinataire sans mandat"),
        ("acc-1", "Amazon", "0", "Montant nul"),
        (
            "acc-1",
            "Scierie Dupont",
            "75.00",
            "Planches (solde restant : 20 €)",
        ),
        (
            "acc-1",
            "Scierie Dupont",
            "20.00",
            "Solde exactement épuisé",
        ),
        ("acc-404", "Amazon", "5.00", "Compte inexistant"),
    ];

    for (account_id, recipient, amount, reason) in scenario {
        let request = PaymentRequest {
            account_id: AccountId(account_id.into()),
            recipient: recipient.into(),
            amount: eur(amount),
            reason: reason.into(),
        };
        let line = format!(
            "{account_id} → {recipient:<15} {:>9}  ({reason})",
            eur(amount).to_string()
        );

        // Result<Decision, PaymentError> : deux niveaux, deux `match`.
        match engine.request_payment(request) {
            Ok(decision) => println!("{line}\n    {}", describe(decision)),
            Err(error) => println!("{line}\n    ⚠ ERREUR : {}", describe_error(&error)),
        }
    }

    let balance = engine.get_balance(&acc).expect("le compte existe");
    println!("\nSolde final acc-1 : {balance}");
    println!(
        "Historique : {} décisions enregistrées",
        engine.get_history().len()
    );

    // Le parsing refuse plus de 2 décimales :
    println!(
        "\n\"49.999\".parse::<Money>() = {:?}",
        "49.999".parse::<Money>()
    );

    if show_json {
        println!(
            "\n{}",
            serde_json::to_string_pretty(&engine).expect("sérialisation JSON")
        );
    }
}

/// `match` EXHAUSTIF : ajoute une variante à `DeclineReason` et ce code ne
/// compile plus tant qu'elle n'est pas traitée ici.
fn describe(decision: Decision) -> String {
    match decision {
        Decision::Approved => "✅ APPROUVÉ".into(),
        Decision::Declined(reason) => {
            let why = match reason {
                DeclineReason::RecipientNotAllowed => "aucun mandat pour ce destinataire",
                DeclineReason::AmountOverLimit => "montant au-dessus du plafond du mandat",
                DeclineReason::InsufficientFunds => "solde insuffisant",
                DeclineReason::InvalidAmount => "montant invalide (0)",
            };
            format!("❌ REFUSÉ : {why} ({reason:?})")
        }
    }
}

fn describe_error(error: &PaymentError) -> String {
    match error {
        PaymentError::AccountNotFound(id) => format!("compte {} introuvable", id.0),
        PaymentError::AccountAlreadyExists(id) => format!("compte {} déjà existant", id.0),
        PaymentError::Overdraft => "découvert refusé (invariant violé)".into(),
    }
}

/// "49.99" → Money. Panique si la chaîne est invalide : acceptable pour des
/// constantes de démo écrites en dur, jamais pour une saisie utilisateur.
fn eur(s: &str) -> Money {
    s.parse()
        .unwrap_or_else(|e| panic!("montant de démo invalide {s:?} : {e:?}"))
}

fn mandate(id: &str, account: &AccountId, recipient: &str, max: &str) -> Mandate {
    Mandate {
        id: MandateId(id.into()),
        account_id: account.clone(),
        recipient: recipient.into(),
        max_per_payment: eur(max),
    }
}
