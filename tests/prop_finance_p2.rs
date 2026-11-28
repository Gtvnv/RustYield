mod common;

use proptest::prelude::*;
use rust_decimal::Decimal;
use rustyield::finance::calcular_resumo;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    // Feature: rust-investment-portfolio, Property 2: Valor_Total_Atual soma apenas ativos com valor atual disponível
    // **Validates: Requirements 8.2, 8.8**
    #[test]
    fn p2_valor_total_atual_soma_apenas_ativos_com_valor_atual(ativos in common::lista_ativos()) {
        let esperado = ativos
            .iter()
            .filter_map(|a| a.valor_atual.map(|v| a.quantidade * v))
            .fold(Decimal::ZERO, |acc, x| acc + x);
        let ids_sem_valor: Vec<_> = ativos
            .iter()
            .filter(|a| a.valor_atual.is_none())
            .map(|a| a.id)
            .collect();

        let resumo = calcular_resumo(&ativos);

        prop_assert_eq!(resumo.valor_total_atual, esperado);
        prop_assert_eq!(resumo.ativos_sem_valor_atual, ids_sem_valor);
    }
}
