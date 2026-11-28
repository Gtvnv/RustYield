mod common;

use common::*;
use proptest::prelude::*;
use rustyield::validation::money::parse_campo_formulario;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    // Feature: rust-investment-portfolio, Property 11: Parser de campo de formulário rejeita formatos inválidos
    // **Validates: Requirements 10.2, 10.4, 10.8, 13.1, 13.2**
    #[test]
    fn rejeita_malformado_monetario(texto in texto_malformado_monetario()) {
        prop_assert!(parse_campo_formulario(&texto, 2).is_err(), "aceitou {:?}", texto);
    }

    // Feature: rust-investment-portfolio, Property 11: Parser de campo de formulário rejeita formatos inválidos
    // **Validates: Requirements 10.2, 10.4, 10.8, 13.1, 13.2**
    #[test]
    fn rejeita_malformado_quantidade(texto in texto_malformado_quantidade()) {
        prop_assert!(parse_campo_formulario(&texto, 8).is_err(), "aceitou {:?}", texto);
    }

    // Feature: rust-investment-portfolio, Property 11: Parser de campo de formulário rejeita formatos inválidos
    // **Validates: Requirements 10.2, 10.4, 10.8, 13.1, 13.2**
    #[test]
    fn nunca_rejeita_valido_monetario(
        v in decimal_monetario(),
        sep in prop_oneof![Just('.'), Just(',')],
        esq in "[ ]{0,3}",
        dir in "[ ]{0,3}",
    ) {
        let texto = format!("{esq}{}{dir}", texto_valido(v, sep));
        prop_assert_eq!(parse_campo_formulario(&texto, 2), Ok(v), "texto {:?}", texto);
    }

    // Feature: rust-investment-portfolio, Property 11: Parser de campo de formulário rejeita formatos inválidos
    // **Validates: Requirements 10.2, 10.4, 10.8, 13.1, 13.2**
    #[test]
    fn nunca_rejeita_valido_quantidade(
        v in decimal_quantidade(),
        sep in prop_oneof![Just('.'), Just(',')],
    ) {
        let texto = texto_valido(v, sep);
        prop_assert_eq!(parse_campo_formulario(&texto, 8), Ok(v), "texto {:?}", texto);
    }
}
