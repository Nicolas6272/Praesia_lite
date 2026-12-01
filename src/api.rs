//! V2 : l'API HTTP (Axum) autour du moteur.
//!
//! TS : c'est l'équivalent d'un routeur Express/Hono. Chaque handler reçoit
//! des "extracteurs" typés (`State`, `Json<T>`, `Path`, `Query`) : si le
//! JSON ne correspond pas au type, Axum répond 4xx AVANT d'appeler le handler
//! (≈ un middleware zod automatique).
//!
//! Le moteur reste la seule source de vérité métier : l'API ne fait que
//! traduire HTTP ↔ types du domaine, puis sauvegarde l'état en JSON.

use crate::engine::PaymentEngine;
use crate::model::{
    Account, AccountId, Decision, DeclineReason, HistoryEntry, Mandate, MandateId, PaymentError,
    PaymentRequest,
};
use crate::money::{Money, MoneyParseError};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

// ---------------------------------------------------------------------------
// État partagé
// ---------------------------------------------------------------------------
// Axum traite les requêtes en parallèle sur plusieurs threads. Pour partager
// le moteur :
// - `Arc<T>`   = pointeur partagé, compté (≈ une référence JS, mais thread-safe)
// - `Mutex<T>` = un seul thread à la fois peut obtenir le `&mut PaymentEngine`
// Le compilateur REFUSE de partager le moteur entre threads sans ce verrou.
// C'est notre réponse minimale à la concurrence : les paiements sont
// sérialisés, deux débits ne peuvent pas se chevaucher.

pub struct AppState {
    engine: Mutex<PaymentEngine>,
    /// Fichier de sauvegarde. `None` = en mémoire seulement (tests).
    state_file: Option<PathBuf>,
}

pub type SharedState = Arc<AppState>;

impl AppState {
    pub fn in_memory() -> SharedState {
        Arc::new(AppState {
            engine: Mutex::new(PaymentEngine::new()),
            state_file: None,
        })
    }

    /// Recharge l'état depuis le fichier s'il existe, sinon part de zéro.
    pub fn load(path: PathBuf) -> Result<SharedState, String> {
        let engine = if path.exists() {
            let raw =
                std::fs::read_to_string(&path).map_err(|e| format!("lecture {path:?} : {e}"))?;
            serde_json::from_str(&raw).map_err(|e| format!("JSON invalide dans {path:?} : {e}"))?
        } else {
            PaymentEngine::new()
        };
        Ok(Arc::new(AppState {
            engine: Mutex::new(engine),
            state_file: Some(path),
        }))
    }

    /// Prend le verrou, exécute `f` sur le moteur, sauvegarde si `f` a modifié
    /// l'état. Le verrou est tenu pendant la sauvegarde : le fichier reflète
    /// toujours un état cohérent.
    fn mutate<T>(&self, f: impl FnOnce(&mut PaymentEngine) -> T) -> T {
        // `.lock()` renvoie Err seulement si un autre thread a paniqué avec le
        // verrou ; on récupère quand même l'état (`into_inner`).
        let mut engine = self
            .engine
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let result = f(&mut engine);
        if let Some(path) = &self.state_file
            && let Err(e) = save(&engine, path)
        {
            eprintln!("⚠ sauvegarde impossible dans {path:?} : {e}");
        }
        result
    }

    fn read<T>(&self, f: impl FnOnce(&PaymentEngine) -> T) -> T {
        let engine = self
            .engine
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        f(&engine)
    }
}

/// Écrit dans un fichier temporaire puis renomme : un crash en pleine
/// écriture ne laisse jamais un JSON à moitié écrit.
fn save(engine: &PaymentEngine, path: &PathBuf) -> std::io::Result<()> {
    let json = serde_json::to_vec_pretty(engine).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, path)
}

// ---------------------------------------------------------------------------
// Routes
// ---------------------------------------------------------------------------

pub fn router(state: SharedState) -> Router {
    Router::new()
        .route("/accounts", post(create_account))
        .route("/accounts/{id}/balance", get(get_balance))
        .route("/mandates", post(create_mandate))
        .route("/payments", post(request_payment))
        .route("/history", get(get_history))
        .with_state(state)
}

// ---------------------------------------------------------------------------
// Corps de requête / réponse (DTO)
// ---------------------------------------------------------------------------
// Les montants arrivent en texte ("49.99") et passent par `Money::from_str` :
// un seul point de validation, le même que la CLI.

#[derive(Deserialize)]
struct CreateAccountBody {
    id: String,
    initial_balance: String,
}

#[derive(Deserialize)]
struct CreateMandateBody {
    id: String,
    account_id: String,
    recipient: String,
    max_per_payment: String,
}

#[derive(Deserialize)]
struct PaymentBody {
    account_id: String,
    recipient: String,
    amount: String,
    reason: String,
}

#[derive(Deserialize)]
struct HistoryQuery {
    account_id: Option<String>,
}

/// Un montant lisible par un humain ET par une machine.
#[derive(Serialize)]
struct MoneyView {
    cents: u64,
    display: String,
}

impl From<Money> for MoneyView {
    fn from(money: Money) -> Self {
        MoneyView {
            cents: money.cents,
            display: money.to_string(),
        }
    }
}

#[derive(Serialize)]
struct AccountView {
    id: AccountId,
    balance: MoneyView,
}

impl From<&Account> for AccountView {
    fn from(account: &Account) -> Self {
        AccountView {
            id: account.id.clone(),
            balance: account.balance.into(),
        }
    }
}

#[derive(Serialize)]
struct MandateView {
    id: MandateId,
    account_id: AccountId,
    recipient: String,
    max_per_payment: MoneyView,
}

#[derive(Serialize)]
struct PaymentView {
    /// "approved" | "declined" : facile à lire pour un agent IA.
    status: &'static str,
    decision: Decision,
    decline_reason: Option<DeclineReason>,
    message: String,
    balance_after: MoneyView,
}

#[derive(Serialize)]
struct HistoryView {
    seq: u64,
    account_id: AccountId,
    recipient: String,
    amount: MoneyView,
    reason: String,
    status: &'static str,
    decision: Decision,
    message: String,
}

impl From<&HistoryEntry> for HistoryView {
    fn from(entry: &HistoryEntry) -> Self {
        HistoryView {
            seq: entry.seq,
            account_id: entry.request.account_id.clone(),
            recipient: entry.request.recipient.clone(),
            amount: entry.request.amount.into(),
            reason: entry.request.reason.clone(),
            status: status(entry.decision),
            decision: entry.decision,
            message: message(entry.decision),
        }
    }
}

fn status(decision: Decision) -> &'static str {
    match decision {
        Decision::Approved => "approved",
        Decision::Declined(_) => "declined",
    }
}

fn message(decision: Decision) -> String {
    match decision {
        Decision::Approved => "paiement approuvé et débité".into(),
        Decision::Declined(reason) => format!("paiement refusé : {}", reason.explain()),
    }
}

// ---------------------------------------------------------------------------
// Erreurs HTTP
// ---------------------------------------------------------------------------
// Un REFUS de paiement n'est PAS une erreur HTTP : c'est un 200 avec
// status "declined". Les erreurs ci-dessous veulent dire "requête impossible
// à évaluer" (même distinction que Result<Decision, PaymentError>).

enum ApiError {
    Payment(PaymentError),
    BadAmount {
        field: &'static str,
        error: MoneyParseError,
    },
}

/// Permet d'utiliser `?` sur un `Result<_, PaymentError>` dans un handler.
impl From<PaymentError> for ApiError {
    fn from(error: PaymentError) -> Self {
        ApiError::Payment(error)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            ApiError::Payment(PaymentError::AccountNotFound(id)) => (
                StatusCode::NOT_FOUND,
                "account_not_found",
                format!("compte {} introuvable", id.0),
            ),
            ApiError::Payment(PaymentError::AccountAlreadyExists(id)) => (
                StatusCode::CONFLICT,
                "account_already_exists",
                format!("le compte {} existe déjà", id.0),
            ),
            ApiError::Payment(PaymentError::MandateAlreadyExists(id)) => (
                StatusCode::CONFLICT,
                "mandate_already_exists",
                format!("le mandat {} existe déjà", id.0),
            ),
            ApiError::Payment(PaymentError::Overdraft) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "overdraft",
                "invariant violé : débit au-delà du solde".into(),
            ),
            ApiError::BadAmount { field, error } => {
                let why = match error {
                    MoneyParseError::Empty => "vide",
                    MoneyParseError::TooManyDecimals => "plus de 2 décimales",
                    MoneyParseError::InvalidFormat => "format invalide (attendu : \"49.99\")",
                    MoneyParseError::Overflow => "montant trop grand",
                };
                (
                    StatusCode::BAD_REQUEST,
                    "invalid_amount",
                    format!("{field} : {why}"),
                )
            }
        };
        (
            status,
            Json(serde_json::json!({ "error": code, "message": message })),
        )
            .into_response()
    }
}

fn parse_amount(field: &'static str, raw: &str) -> Result<Money, ApiError> {
    raw.trim()
        .parse::<Money>()
        .map_err(|error| ApiError::BadAmount { field, error })
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------
// `async fn` comme en TS. Le type de retour `Result<..., ApiError>` : Axum
// appelle `into_response` sur l'un ou l'autre.

async fn create_account(
    State(state): State<SharedState>,
    Json(body): Json<CreateAccountBody>,
) -> Result<(StatusCode, Json<AccountView>), ApiError> {
    let balance = parse_amount("initial_balance", &body.initial_balance)?;
    let id = AccountId(body.id);
    state.mutate(|engine| engine.create_account(id.clone(), balance))?;
    Ok((
        StatusCode::CREATED,
        Json(AccountView {
            id,
            balance: balance.into(),
        }),
    ))
}

async fn create_mandate(
    State(state): State<SharedState>,
    Json(body): Json<CreateMandateBody>,
) -> Result<(StatusCode, Json<MandateView>), ApiError> {
    let max = parse_amount("max_per_payment", &body.max_per_payment)?;
    let mandate = Mandate {
        id: MandateId(body.id),
        account_id: AccountId(body.account_id),
        recipient: body.recipient,
        max_per_payment: max,
    };
    let view = MandateView {
        id: mandate.id.clone(),
        account_id: mandate.account_id.clone(),
        recipient: mandate.recipient.clone(),
        max_per_payment: max.into(),
    };
    state.mutate(|engine| engine.create_mandate(mandate))?;
    Ok((StatusCode::CREATED, Json(view)))
}

async fn request_payment(
    State(state): State<SharedState>,
    Json(body): Json<PaymentBody>,
) -> Result<Json<PaymentView>, ApiError> {
    let amount = parse_amount("amount", &body.amount)?;
    let account_id = AccountId(body.account_id);
    let request = PaymentRequest {
        account_id: account_id.clone(),
        recipient: body.recipient,
        amount,
        reason: body.reason,
    };

    // Décision + solde lus sous le MÊME verrou : pas d'incohérence possible.
    let (decision, balance) = state.mutate(|engine| {
        let decision = engine.request_payment(request)?;
        let balance = engine
            .get_balance(&account_id)
            .unwrap_or(Money::from_cents(0));
        Ok::<_, PaymentError>((decision, balance))
    })?;

    let decline_reason = match decision {
        Decision::Approved => None,
        Decision::Declined(reason) => Some(reason),
    };
    Ok(Json(PaymentView {
        status: status(decision),
        decision,
        decline_reason,
        message: message(decision),
        balance_after: balance.into(),
    }))
}

async fn get_balance(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<Json<AccountView>, ApiError> {
    let id = AccountId(id);
    state
        .read(|engine| engine.get_account(&id).map(AccountView::from))
        .map(Json)
        .ok_or(ApiError::Payment(PaymentError::AccountNotFound(id)))
}

async fn get_history(
    State(state): State<SharedState>,
    Query(query): Query<HistoryQuery>,
) -> Result<Json<Vec<HistoryView>>, ApiError> {
    let filter = query.account_id.map(AccountId);
    state.read(|engine| {
        if let Some(id) = &filter
            && engine.get_account(id).is_none()
        {
            return Err(ApiError::Payment(PaymentError::AccountNotFound(id.clone())));
        }
        Ok(Json(
            engine
                .get_history()
                .iter()
                .filter(|entry| {
                    filter
                        .as_ref()
                        .is_none_or(|id| &entry.request.account_id == id)
                })
                .map(HistoryView::from)
                .collect(),
        ))
    })
}

// ---------------------------------------------------------------------------
// Tests : on appelle le routeur directement, sans ouvrir de port
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use serde_json::{Value, json};
    use tower::ServiceExt; // .oneshot()

    async fn call(
        app: &Router,
        method: &str,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(body.map_or(Body::empty(), |b| Body::from(b.to_string())))
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, json)
    }

    async fn app_with_account() -> Router {
        let app = router(AppState::in_memory());
        call(
            &app,
            "POST",
            "/accounts",
            Some(json!({"id": "acc-1", "initial_balance": "100.00"})),
        )
        .await;
        call(
            &app,
            "POST",
            "/mandates",
            Some(json!({"id": "m-1", "account_id": "acc-1", "recipient": "Amazon", "max_per_payment": "50.00"})),
        )
        .await;
        app
    }

    #[tokio::test]
    async fn full_flow_approve_decline_balance_history() {
        let app = app_with_account().await;

        let (status, body) = call(
            &app,
            "POST",
            "/payments",
            Some(json!({"account_id": "acc-1", "recipient": "Amazon", "amount": "49.99", "reason": "clavier"})),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["status"], "approved");
        assert_eq!(body["balance_after"]["cents"], 5001);

        let (status, body) = call(
            &app,
            "POST",
            "/payments",
            Some(json!({"account_id": "acc-1", "recipient": "Amazon", "amount": "50.01", "reason": "écran"})),
        )
        .await;
        assert_eq!(status, StatusCode::OK); // un refus n'est pas une erreur HTTP
        assert_eq!(body["status"], "declined");
        assert_eq!(body["decline_reason"], "AmountOverLimit");

        let (_, body) = call(&app, "GET", "/accounts/acc-1/balance", None).await;
        assert_eq!(body["balance"]["display"], "50.01 €");

        let (_, body) = call(&app, "GET", "/history?account_id=acc-1", None).await;
        assert_eq!(body.as_array().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn unknown_account_is_404() {
        let app = app_with_account().await;
        let (status, body) = call(
            &app,
            "POST",
            "/payments",
            Some(json!({"account_id": "acc-404", "recipient": "Amazon", "amount": "1", "reason": "x"})),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"], "account_not_found");
    }

    #[tokio::test]
    async fn three_decimals_is_400() {
        let app = app_with_account().await;
        let (status, body) = call(
            &app,
            "POST",
            "/payments",
            Some(json!({"account_id": "acc-1", "recipient": "Amazon", "amount": "1.999", "reason": "x"})),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"], "invalid_amount");
    }

    #[tokio::test]
    async fn duplicate_account_is_409() {
        let app = app_with_account().await;
        let (status, _) = call(
            &app,
            "POST",
            "/accounts",
            Some(json!({"id": "acc-1", "initial_balance": "1"})),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT);
    }
}
