mod common;

use proptest::prelude::*;
use rust_decimal::Decimal;
use rustyield::finance::calcular_resumo;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    // Feature: rust-investment-portfolio, Property 1: Valor_Total_Investido é a soma exata de quantidade × preço médio
    // **Validates: Requirements 8.1**
    #[test]
    fn p1_valor_total_investido_e_soma_exata(ativos in common::lista_ativos()) {
        let esperado: Decimal = ativos
            .iter()
            .map(|a| a.quantidade * a.preco_medio)
            .sum();

        let resumo = calcular_resumo(&ativos);

        prop_assert_eq!(resumo.valor_total_investido, esperado);
    }
}
