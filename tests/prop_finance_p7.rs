mod common;

use proptest::prelude::*;
use rustyield::finance::calcular_resumo;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    // Feature: rust-investment-portfolio, Property 7: Confluência, a ordem dos ativos não altera os totais calculados
    // **Validates: Requirements 8.11, 12.5**
    #[test]
    fn p7_ordem_dos_ativos_nao_altera_totais((original, permutada) in common::lista_e_permutacao()) {
        let a = calcular_resumo(&original);
        let b = calcular_resumo(&permutada);

        prop_assert_eq!(a.valor_total_investido, b.valor_total_investido);
        prop_assert_eq!(a.valor_total_atual, b.valor_total_atual);
        prop_assert_eq!(a.resultado_absoluto, b.resultado_absoluto);
        prop_assert_eq!(a.resultado_percentual, b.resultado_percentual);
        prop_assert_eq!(&a.totais_por_tipo, &b.totais_por_tipo);

        // A ordem de `ativos_sem_valor_atual` segue a entrada: compara como conjunto ordenado.
        let mut ids_a = a.ativos_sem_valor_atual.clone();
        let mut ids_b = b.ativos_sem_valor_atual.clone();
        ids_a.sort();
        ids_b.sort();
        prop_assert_eq!(ids_a, ids_b);
    }
}
