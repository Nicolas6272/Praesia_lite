//! V2 : serveur HTTP.
//!
//!   cargo run --bin server
//!
//! Variables d'environnement :
//!   PRAESIA_ADDR   adresse d'écoute (défaut 127.0.0.1:3000)
//!   PRAESIA_STATE  fichier de sauvegarde JSON (défaut praesia-state.json)

use praesia_lite::api::{AppState, router};
use std::path::PathBuf;

/// `#[tokio::main]` démarre le runtime async (≈ la boucle d'événements de
/// Node, que Rust n'a pas par défaut) puis appelle notre `async fn main`.
#[tokio::main]
async fn main() {
    let addr = std::env::var("PRAESIA_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let state_file = PathBuf::from(
        std::env::var("PRAESIA_STATE").unwrap_or_else(|_| "praesia-state.json".into()),
    );

    let state = AppState::load(state_file.clone()).unwrap_or_else(|e| {
        eprintln!("impossible de charger l'état : {e}");
        std::process::exit(1);
    });

    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .unwrap_or_else(|e| {
            eprintln!("impossible d'écouter sur {addr} : {e}");
            std::process::exit(1);
        });

    println!(
        "praesia-lite API sur http://{addr}  (état : {})",
        state_file.display()
    );
    println!("  POST /accounts  POST /mandates  POST /payments");
    println!("  GET  /accounts/{{id}}/balance  GET /history[?account_id=]");

    axum::serve(listener, router(state))
        .await
        .expect("serveur HTTP");
}
