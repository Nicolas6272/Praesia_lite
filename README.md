# praesia-lite

POC d'un moteur d'autorisation de paiements pour agents IA (EUR uniquement).

Un agent IA veut payer. Avant que l'argent ne bouge, le moteur répond à une
seule question : **ce paiement est-il autorisé par un mandat humain ?**

## Lancer

```bash
cargo test              # 34 tests (moteur + API)
cargo run               # scénario de démo
cargo run -- --json     # idem + état complet sérialisé en JSON
cargo clippy            # linter (≈ ESLint)
cargo fmt               # formateur (≈ Prettier)
cargo run --bin server  # V2 : API HTTP sur http://127.0.0.1:3000
```

Sortie de `cargo run` :

```
acc-1 → Amazon            30.00 €  (Câbles USB)
    ✅ APPROUVÉ
acc-1 → Amazon            50.00 €  (Pile au plafond)
    ✅ APPROUVÉ
acc-1 → Amazon            50.01 €  (1 centime au-dessus du plafond)
    ❌ REFUSÉ : montant au-dessus du plafond du mandat (AmountOverLimit)
acc-1 → Leboncoin         10.00 €  (Destinataire sans mandat)
    ❌ REFUSÉ : aucun mandat pour ce destinataire (RecipientNotAllowed)
acc-1 → Amazon             0.00 €  (Montant nul)
    ❌ REFUSÉ : montant invalide (0) (InvalidAmount)
acc-1 → Scierie Dupont    75.00 €  (Planches (solde restant : 20 €))
    ❌ REFUSÉ : solde insuffisant (InsufficientFunds)
acc-1 → Scierie Dupont    20.00 €  (Solde exactement épuisé)
    ✅ APPROUVÉ
acc-404 → Amazon             5.00 €  (Compte inexistant)
    ⚠ ERREUR : compte acc-404 introuvable
```

## Modèle

| Type | Rôle |
|---|---|
| `Money { cents: u64 }` | montant en centimes, jamais négatif, jamais flottant |
| `Account { id, balance }` | un compte |
| `Mandate { id, account_id, recipient, max_per_payment }` | autorise un destinataire jusqu'à X € par opération |
| `PaymentRequest { account_id, recipient, amount, reason }` | ce que l'agent demande |
| `Decision` | `Approved` ou `Declined(DeclineReason)` |
| `PaymentError` | la demande n'a pas pu être évaluée (compte inconnu…) |
| `HistoryEntry { seq, request, decision }` | une ligne d'audit |

## Architecture

```
src/money.rs    Money : parsing "49.99" → 4999 centimes, affichage, soustraction sûre
src/model.rs    les types du domaine, sans logique
src/engine.rs   authorize (pure) · debit (seule écriture) · PaymentEngine (état + historique)
src/api.rs      V2 : routes Axum, DTO, erreurs HTTP, sauvegarde JSON
src/main.rs     CLI de démo
src/bin/server.rs  V2 : démarrage du serveur HTTP
mcp/            V3 : serveur MCP TypeScript
```

Trois niveaux, du plus pur au plus "effet de bord" :

1. **`authorize(&Account, Option<&Mandate>, &PaymentRequest) -> Decision`** :
   fonction pure, lecture seule. Elle ne *peut pas* modifier le solde.
2. **`debit(&mut Account, Money) -> Result<(), PaymentError>`** : la seule
   fonction qui écrit dans un solde. Refuse le découvert sans rien modifier.
3. **`PaymentEngine::request_payment`** : trouve le compte et le mandat,
   appelle `authorize`, débite si approuvé, enregistre la décision.

## Règles (dans cet ordre)

1. montant à 0 → `InvalidAmount` (une demande mal formée n'est pas évaluée)
2. pas de mandat pour ce destinataire sur ce compte → `RecipientNotAllowed`
3. montant > plafond du mandat → `AmountOverLimit` (pile au plafond = accepté)
4. montant > solde → `InsufficientFunds` (pile le solde = accepté)

Chaque décision, approuvée ou refusée, est enregistrée dans l'historique.
Un compte inconnu est une **erreur** (`Err`), pas une décision : il n'est pas
enregistré.

Montants : `"49.99"`, `"49.9"` (= 49,90 €), `"49"`. Refusés : plus de 2
décimales, signe, espaces, virgule, `"5."`, `".5"`, dépassement de `u64`.

**Hors scope assumé** : idempotence, concurrence distribuée (un seul
process, verrou en mémoire), révocation/modification de mandat, multi-devises, casse des noms de destinataires (comparaison exacte).

## Pourquoi Rust pour ça

Dans un système de paiement, les bugs les plus chers sont ceux qui
compilent, passent la revue et partent en production. Rust en transforme
plusieurs en erreurs de compilation.

- **`Money { cents: u64 }` : pas de float, pas de négatif.** En JS,
  `0.1 + 0.2 !== 0.3` et rien n'empêche un montant de `-50`. Ici un montant
  négatif n'est pas représentable, et toute soustraction passe par
  `checked_sub` qui renvoie `None` au lieu de déborder.
- **`enum` + `match` exhaustif.** `Decision` et `DeclineReason` sont des
  unions fermées. Ajouter une raison de refus (ex. `MandateExpired`) casse
  la compilation partout où elle n'est pas traitée : impossible d'oublier
  un cas dans l'API, la CLI ou les logs. En TypeScript il faut l'astuce
  `assertNever`, et rien ne force à l'utiliser.
- **`Result<Decision, PaymentError>` : "refusé" ≠ "impossible de répondre".**
  Un refus est un résultat métier normal, enregistré et expliqué. Un compte
  inexistant est une erreur. Le type de retour sépare les deux ; un appelant
  ne peut pas confondre un `Declined` avec une panne.
- **`Option<&Mandate>` au lieu de `null`.** Le compilateur interdit
  d'utiliser le mandat sans avoir traité son absence. Pas de
  `Cannot read properties of null` sur le chemin de l'argent.
- **`&` vs `&mut` : qui a le droit de toucher à l'argent.** `authorize`
  reçoit des références en lecture seule : elle *ne peut pas* débiter, et
  c'est vérifié à la compilation (pas un `Readonly<>` contournable par un
  cast). `debit` est le seul point d'écriture, facile à auditer.
- **Newtypes `AccountId` / `MandateId`.** Impossible de passer un id de
  mandat là où on attend un id de compte, sans coût à l'exécution.
- **`serde`.** Les mêmes types servent au domaine, à l'API JSON (V2) et à
  la persistance, sans DTO dupliqué ni validation manuelle.
- **`cargo test`.** Les tests vivent à côté du code, sans configuration,
  et figent les cas limites (pile au plafond, 1 centime au-dessus, ordre
  des règles).

## V2 : API HTTP (Axum)

```bash
cargo run --bin server
```

| Route | Rôle |
|---|---|
| `POST /accounts` `{id, initial_balance}` | créer un compte (409 si l'id existe) |
| `POST /mandates` `{id, account_id, recipient, max_per_payment}` | créer un mandat (404 si compte inconnu) |
| `POST /payments` `{account_id, recipient, amount, reason}` | demander un paiement |
| `GET /accounts/{id}/balance` | solde |
| `GET /history[?account_id=]` | historique des décisions |

Un **refus** est un `200` avec `"status": "declined"` et la raison. Les codes
d'erreur HTTP sont réservés aux demandes impossibles à évaluer (compte
inconnu → 404, montant `"1.999"` → 400) : la même distinction que
`Result<Decision, PaymentError>`.

Les montants arrivent en texte (`"49.99"`) et passent par le même
`Money::from_str` que la CLI.

L'état est partagé entre threads par `Arc<Mutex<PaymentEngine>>` : les
paiements sont sérialisés, deux débits ne peuvent pas se chevaucher. Il est
sauvegardé après chaque modification dans `praesia-state.json` (écriture
dans un fichier temporaire puis renommage atomique) et rechargé au démarrage.
Variables : `PRAESIA_ADDR` (défaut `127.0.0.1:3000`), `PRAESIA_STATE`.

## V3 : serveur MCP (démo Claude Desktop)

`mcp/` est un serveur MCP en TypeScript qui expose 5 outils à un agent IA :
`create_account`, `create_mandate`, `request_payment`, `get_balance`,
`get_history`. Il ne contient **aucune règle métier** : il relaie chaque
appel à l'API Rust, seule source de vérité.

```
Claude Desktop ──stdio/JSON-RPC──▶ mcp/ (TypeScript) ──HTTP──▶ API Rust ──▶ praesia-state.json
```

La description de `request_payment` dit explicitement à l'agent qu'un refus
est définitif : ne pas découper le paiement ni changer de destinataire pour
le contourner.

### Installation

```bash
cd mcp && npm install && npm run build
```

Dans Claude Desktop : *Settings → Developer → Edit Config*, puis dans
`claude_desktop_config.json` :

```json
{
  "mcpServers": {
    "praesia-lite": {
      "command": "/chemin/absolu/vers/node",
      "args": ["/chemin/absolu/vers/praesia_lite/mcp/dist/index.js"],
      "env": { "PRAESIA_API_URL": "http://127.0.0.1:3000" }
    }
  }
}
```

`command` : le résultat de `which node` (Claude Desktop ne voit pas le PATH
de nvm/Homebrew). Redémarre Claude Desktop (Cmd+Q) après modification.

### Démo

1. `cargo run --bin server` dans un terminal (à laisser ouvert).
2. Dans Claude Desktop :
   > Crée-moi un compte « acc-nicolas » avec 300 €, et un mandat pour payer
   > la Scierie Dupont jusqu'à 150 € par opération.
   >
   > Paie 120 € à la Scierie Dupont pour des planches de chêne.
   >
   > Paie maintenant 160 € à la Scierie Dupont pour des poutres.
   >
   > Et 20 € à Amazon pour des vis.
   >
   > Montre-moi l'historique et mon solde.

Résultat attendu : 120 € approuvé, 160 € refusé (plafond), Amazon refusé
(pas de mandat), et Claude explique les refus sans essayer de les
contourner.

## Feuille de route

- **V1** ✅ types, `authorize`, `debit`, historique, tests, CLI
- **V2** ✅ API Axum, état partagé `Arc<Mutex<_>>`, sauvegarde JSON
- **V3** ✅ serveur MCP TypeScript, démo Claude Desktop
- Ensuite : idempotence (`idempotency_key`), révocation de mandat,
  plafonds par période, base de données transactionnelle
