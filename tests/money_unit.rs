//! Testes unitários de exemplo do módulo monetário (API pública).
//! Requisitos: 10.3, 10.4, 13.1, 13.2, 13.3.

use rust_decimal::Decimal;
use rustyield::validation::money::{formatar_monetario, parse_campo_formulario, ErroParse};
use std::str::FromStr;

fn d(s: &str) -> Decimal {
    Decimal::from_str(s).unwrap()
}

#[test]
fn formata_1234_5_como_real_brasileiro() {
    assert_eq!(formatar_monetario(d("1234.5")), "R$ 1.234,50");
}

#[test]
fn formata_zero() {
    assert_eq!(formatar_monetario(Decimal::ZERO), "R$ 0,00");
}

#[test]
fn aceita_virgula_e_ponto_como_separador_decimal() {
    assert_eq!(parse_campo_formulario("1,5", 2), Ok(d("1.5")));
    assert_eq!(parse_campo_formulario("1.5", 2), Ok(d("1.5")));
}

#[test]
fn rejeita_separador_de_milhar_e_multiplos_separadores() {
    assert!(parse_campo_formulario("1.234,56", 2).is_err());
    assert!(parse_campo_formulario("1,2,3", 2).is_err());
}

#[test]
fn rejeita_negativo_vazio_e_nao_numerico() {
    assert_eq!(parse_campo_formulario("-1", 2), Err(ErroParse::Negativo));
    assert_eq!(parse_campo_formulario("", 2), Err(ErroParse::Vazio));
    assert_eq!(
        parse_campo_formulario("abc", 2),
        Err(ErroParse::FormatoInvalido)
    );
}

#[test]
fn respeita_limite_maximo() {
    assert_eq!(
        parse_campo_formulario("999999999,99", 2),
        Ok(d("999999999.99"))
    );
    assert!(parse_campo_formulario("1000000000", 2).is_err());
}
