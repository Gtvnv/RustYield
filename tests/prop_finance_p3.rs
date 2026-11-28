mod common;

use proptest::prelude::*;
use rust_decimal::Decimal;
use rustyield::finance::calcular_resumo;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    // Feature: rust-investment-portfolio, Property 3: Resultado absoluto é a diferença entre os totais
    // **Validates: Requirements 8.3, 8.5**
    #[test]
    fn p3_resultado_absoluto_e_diferenca_entre_totais(ativos in common::lista_ativos()) {
        let r = calcular_resumo(&ativos);
        prop_assert_eq!(
            r.resultado_absoluto,
            r.valor_total_atual - r.valor_total_investido
        );
    }

    // Feature: rust-investment-portfolio, Property 3: Resultado absoluto é a diferença entre os totais
    // **Validates: Requirements 8.3, 8.5**
    #[test]
    fn p3_carteira_vazia_tem_resultado_zero(_n in 0..100u8) {
        let r = calcular_resumo(&[]);
        prop_assert_eq!(r.resultado_absoluto, Decimal::ZERO);
    }
}
