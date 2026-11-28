mod common;

use proptest::prelude::*;
use rustyield::validation::money::parse_campo_formulario;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    // Feature: rust-investment-portfolio, Property 10: Parser de campo de formulário aceita vírgula e ponto como equivalentes
    // **Validates: Requirements 10.3**
    #[test]
    fn p10_virgula_e_ponto_sao_equivalentes(v in common::decimal_monetario()) {
        let com_virgula = common::texto_valido(v, ',');
        let com_ponto = common::texto_valido(v, '.');

        let r_virgula = parse_campo_formulario(&com_virgula, 2);
        let r_ponto = parse_campo_formulario(&com_ponto, 2);

        prop_assert!(r_virgula.is_ok(), "vírgula falhou: {:?}", com_virgula);
        prop_assert!(r_ponto.is_ok(), "ponto falhou: {:?}", com_ponto);
        prop_assert_eq!(r_virgula.clone(), r_ponto);
        prop_assert_eq!(r_virgula.unwrap(), v);
    }
}
