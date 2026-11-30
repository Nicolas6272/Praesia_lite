# praesia-lite

POC d'un moteur d'autorisation de paiements pour agents IA (EUR uniquement).

## Lancer

```bash
cargo test          # tous les tests
cargo run           # la CLI de démo
cargo clippy        # le linter (≈ ESLint)
cargo fmt           # le formateur (≈ Prettier)
```

## Modèle

| Type | Rôle |
|---|---|
| `Money { cents: u64 }` | montant en centimes, jamais négatif, jamais flottant |
| `Account { id, balance }` | un compte |
| `Mandate { id, account_id, recipient, max_per_payment }` | autorise un destinataire jusqu'à X € par opération |
| `PaymentRequest { account_id, recipient, amount, reason }` | ce que l'agent demande |
| `Decision` | `Approved` ou `Declined(DeclineReason)` |
| `PaymentError` | la demande n'a pas pu être évaluée (compte inconnu) |

## Règles

1. montant à 0 → `InvalidAmount`
2. pas de mandat pour ce destinataire sur ce compte → `RecipientNotAllowed`
3. montant > plafond du mandat → `AmountOverLimit`
4. montant > solde → `InsufficientFunds`

Chaque décision est enregistrée dans l'historique.

**Hors scope assumé** : idempotence, concurrence, révocation/modification de mandat.

## Pourquoi Rust pour ça

<!-- TODO : à rédiger avec tes mots. Pistes : -->
<!-- - Money en u64 : pas de float, pas de négatif représentable -->
<!-- - enum + match exhaustif : ajouter une raison de refus casse la compilation partout où elle n'est pas gérée -->
<!-- - Result<Decision, PaymentError> : "refusé" ≠ "impossible de répondre" -->
<!-- - Option<&Mandate> au lieu de null -->
<!-- - & vs &mut : authorize ne PEUT PAS débiter ; debit est le seul point d'écriture -->
<!-- - serde : le même type sert au domaine, à l'API et à la persistance -->
