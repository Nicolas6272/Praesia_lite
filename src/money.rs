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
        self.cents
            .checked_sub(other.cents)
            .map(|c| Money { cents: c })
    }
}

/// `impl FromStr` permet d'écrire `"49.99".parse::<Money>()`.
/// TS : `static parse(s: string): Money` qui *throw*… sauf qu'ici l'erreur
/// fait partie du type de retour : `Result<Money, MoneyParseError>`.
impl FromStr for Money {
    type Err = MoneyParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.is_empty() {
            return Err(MoneyParseError::Empty);
        }

        // "49.99" → ("49", "99") ; "49" → ("49", "").
        // `split_once` renvoie un Option : None s'il n'y a pas de point.
        let (euros_str, decimals_str) = match s.split_once('.') {
            Some((euros, decimals)) => {
                if decimals.is_empty() {
                    return Err(MoneyParseError::InvalidFormat); // "49."
                }
                (euros, decimals)
            }
            None => (s, ""),
        };

        // Uniquement des chiffres ASCII : refuse "-5", "+5", " 5", "1,50",
        // "1.2.3" (le 2e point n'est pas un chiffre), ".5" (partie euros vide).
        let only_digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
        if euros_str.is_empty() || !only_digits(euros_str) || !only_digits(decimals_str) {
            return Err(MoneyParseError::InvalidFormat);
        }

        // Partie décimale → centimes. "9" veut dire 90 centimes, pas 9.
        let decimal_cents: u64 = match decimals_str.len() {
            0 => 0,
            1 => {
                decimals_str
                    .parse::<u64>()
                    .map_err(|_| MoneyParseError::InvalidFormat)?
                    * 10
            }
            2 => decimals_str
                .parse::<u64>()
                .map_err(|_| MoneyParseError::InvalidFormat)?,
            _ => return Err(MoneyParseError::TooManyDecimals),
        };

        // Que des chiffres : le seul échec possible du parse est le dépassement.
        let euros: u64 = euros_str.parse().map_err(|_| MoneyParseError::Overflow)?;

        // euros * 100 + centimes, sans jamais déborder silencieusement.
        let cents = euros
            .checked_mul(100)
            .and_then(|c| c.checked_add(decimal_cents))
            .ok_or(MoneyParseError::Overflow)?;

        Ok(Money { cents })
    }
}

/// `Display` = ce qu'affiche `format!("{}", money)`. ≈ `toString()`.
impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // `{:02}` = sur 2 chiffres minimum, complété par des 0 (5 → "05").
        write!(f, "{}.{:02} €", self.cents / 100, self.cents % 100)
    }
}

/// Tests unitaires dans le même fichier : c'est la convention Rust.
/// `#[cfg(test)]` = ce module n'est compilé que pour `cargo test`
/// (≈ un `money.test.ts`, mais avec accès aux fonctions privées).
#[cfg(test)]
mod tests {
    use super::*; // ≈ import * from "./money"

    /// Petit helper : `"49.99"` → `Result<Money, MoneyParseError>`.
    fn parse(s: &str) -> Result<Money, MoneyParseError> {
        s.parse::<Money>()
    }

    #[test]
    fn parse_two_decimals() {
        assert_eq!(parse("49.99"), Ok(Money::from_cents(4999)));
        assert_eq!(parse("0.01"), Ok(Money::from_cents(1)));
    }

    #[test]
    fn parse_integer() {
        assert_eq!(parse("49"), Ok(Money::from_cents(4900)));
        assert_eq!(parse("0"), Ok(Money::from_cents(0)));
    }

    #[test]
    fn parse_one_decimal() {
        // "49.9" = 49,90 € et pas 49,09 €
        assert_eq!(parse("49.9"), Ok(Money::from_cents(4990)));
        assert_eq!(parse("49.09"), Ok(Money::from_cents(4909)));
    }

    #[test]
    fn parse_rejects_more_than_two_decimals() {
        assert_eq!(parse("49.999"), Err(MoneyParseError::TooManyDecimals));
        assert_eq!(parse("0.001"), Err(MoneyParseError::TooManyDecimals));
    }

    #[test]
    fn parse_rejects_garbage() {
        assert_eq!(parse(""), Err(MoneyParseError::Empty));
        for bad in [
            "abc", "-5", "+5", " 5", "1,50", "1.2.3", ".", ".5", "5.", "1.a",
        ] {
            // le 2e argument de assert_eq! = message affiché si le test échoue
            assert_eq!(
                parse(bad),
                Err(MoneyParseError::InvalidFormat),
                "input: {bad:?}"
            );
        }
    }

    #[test]
    fn parse_rejects_overflow() {
        // u64::MAX = 18446744073709551615 ; ×100 déborde
        assert_eq!(parse("184467440737095517"), Err(MoneyParseError::Overflow));
        assert_eq!(
            parse("99999999999999999999999"),
            Err(MoneyParseError::Overflow)
        );
    }

    #[test]
    fn display_formats_euros() {
        assert_eq!(Money::from_cents(4999).to_string(), "49.99 €");
        assert_eq!(Money::from_cents(5).to_string(), "0.05 €");
        assert_eq!(Money::from_cents(100).to_string(), "1.00 €");
    }

    #[test]
    fn checked_sub_works() {
        let ten = Money::from_cents(1000);
        let three = Money::from_cents(300);
        assert_eq!(ten.checked_sub(three), Some(Money::from_cents(700)));
        assert_eq!(three.checked_sub(ten), None);
        assert_eq!(ten.checked_sub(ten), Some(Money::from_cents(0)));
    }

    #[test]
    fn money_serializes_as_cents_in_json() {
        let json = serde_json::to_string(&Money::from_cents(4999)).unwrap();
        assert_eq!(json, r#"{"cents":4999}"#);
    }
}
