# praesia-lite

POC d'un moteur d'autorisation de paiements pour agents IA (EUR uniquement).

Un agent IA veut payer. Avant que l'argent ne bouge, le moteur répond à une
seule question : **ce paiement est-il autorisé par un mandat humain ?**

## Lancer

```bash
cargo test              # 29 tests
cargo run               # scénario de démo
cargo run -- --json     # idem + état complet sérialisé en JSON
cargo clippy            # linter (≈ ESLint)
cargo fmt               # formateur (≈ Prettier)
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
src/main.rs     CLI de démo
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

**Hors scope assumé** : idempotence, concurrence, révocation/modification de
mandat, multi-devises, casse des noms de destinataires (comparaison exacte).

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

## Feuille de route

- **V1** ✅ types, `authorize`, `debit`, historique, 29 tests, CLI
- **V2** API Axum (`create_account`, `create_mandate`, `request_payment`,
  `get_balance`, `get_history`), état sauvegardé en JSON
- **V3** serveur MCP en TypeScript exposant ces outils (démo Claude Desktop)
