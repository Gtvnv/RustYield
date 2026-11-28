mod common;

use proptest::prelude::*;
use rust_decimal::Decimal;
use rustyield::finance::calcular_resumo;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    // Feature: rust-investment-portfolio, Property 6: Invariante, soma dos totais por tipo é igual ao Valor_Total_Atual
    // **Validates: Requirements 8.10, 12.5**
    #[test]
    fn p6_soma_dos_totais_por_tipo_igual_ao_valor_total_atual(ativos in common::lista_ativos()) {
        let r = calcular_resumo(&ativos);
        let soma: Decimal = r.totais_por_tipo.values().copied().sum();
        prop_assert_eq!(soma, r.valor_total_atual);
    }
}
