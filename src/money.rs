//! Money : un montant en euros stocké en centimes entiers.
//!
//! TS : `type Money = { cents: number }`… sauf qu'en TS `number` est un float
//! (0.1 + 0.2 !== 0.3) et peut être négatif. Ici `u64` = entier non signé
//! 64 bits : un montant négatif est *impossible à construire*.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// `#[derive(...)]` génère du code à la compilation (≈ décorateurs TS, mais
/// résolus statiquement) :
/// - Debug       → affichable avec `{:?}` (≈ console.log d'un objet)
/// - Clone, Copy → copié implicitement comme un `number` (pas de move)
/// - PartialEq, Eq → `==` compare la valeur (pas la référence comme en JS)
/// - PartialOrd, Ord → `<`, `<=` marchent : on compare les `cents`
/// - Serialize, Deserialize → serde, ≈ JSON.stringify/parse mais typé
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Money {
    pub cents: u64,
}

/// Pourquoi le parsing de "49.99" peut échouer.
/// TS : `type MoneyParseError = "Empty" | "TooManyDecimals" | ...`
/// En Rust, un enum peut aussi porter des données (voir `Decision`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoneyParseError {
    Empty,
    TooManyDecimals, // "49.999"
    InvalidFormat,   // "abc", "-5", "1,50", "1.2.3"
    Overflow,        // dépasse u64
}

impl Money {
    /// `const fn` : utilisable à la compilation. ≈ `static zero()` en TS.
    pub const fn from_cents(cents: u64) -> Self {
        Money { cents }
    }

    pub const fn is_zero(&self) -> bool {
        self.cents == 0
    }

    /// Soustraction qui ne peut pas passer sous zéro.
    /// `Option<Money>` = `Money | undefined` en TS, mais le compilateur
    /// t'OBLIGE à traiter le cas `None` avant d'utiliser la valeur.
    pub fn checked_sub(self, other: Money) -> Option<Money> {
        // TODO(toi) : regarde `u64::checked_sub` et `Option::map`.
        todo!()
    }
}

/// `impl FromStr` permet d'écrire `"49.99".parse::<Money>()`.
/// TS : `static parse(s: string): Money` qui *throw*… sauf qu'ici l'erreur
/// fait partie du type de retour : `Result<Money, MoneyParseError>`.
impl FromStr for Money {
    type Err = MoneyParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        // TODO(toi) : "49.99" → 4999, "49" → 4900, "49.9" → 4990,
        // "49.999" → Err(TooManyDecimals), "" → Err(Empty), "-1" → Err(InvalidFormat).
        // Pistes : `s.split_once('.')`, `str::parse::<u64>()`, `checked_mul`,
        // `checked_add`, et l'opérateur `?` (≈ "si erreur, return early").
        todo!()
    }
}

/// `Display` = ce qu'affiche `format!("{}", money)`. ≈ `toString()`.
impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // TODO(toi) : 4999 → "49.99 €", 5 → "0.05 €". Indice : `{:02}`.
        todo!()
    }
}

/// Tests unitaires dans le même fichier : c'est la convention Rust.
/// `#[cfg(test)]` = ce module n'est compilé que pour `cargo test`
/// (≈ un `money.test.ts`, mais avec accès aux fonctions privées).
#[cfg(test)]
mod tests {
    use super::*; // ≈ import * from "./money"

    #[test]
    fn parse_two_decimals() {
        // "49.99" → Money { cents: 4999 }
        todo!()
    }

    #[test]
    fn parse_integer() {
        // "49" → 4900
        todo!()
    }

    #[test]
    fn parse_one_decimal() {
        // "49.9" → 4990 (et pas 4909 !)
        todo!()
    }

    #[test]
    fn parse_rejects_more_than_two_decimals() {
        // "49.999" → Err(MoneyParseError::TooManyDecimals)
        todo!()
    }

    #[test]
    fn parse_rejects_garbage() {
        // "", "abc", "-5", "1,50", "1.2.3", "." → Err(...)
        todo!()
    }

    #[test]
    fn display_formats_euros() {
        // Money::from_cents(4999).to_string() == "49.99 €"
        // Money::from_cents(5).to_string()    == "0.05 €"
        todo!()
    }
}
