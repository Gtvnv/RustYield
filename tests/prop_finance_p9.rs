mod common;

use proptest::prelude::*;
use rustyield::finance::filtrar_por_tipo;
use uuid::Uuid;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    // Feature: rust-investment-portfolio, Property 9: Filtro por tipo retorna somente ativos do tipo informado
    // **Validates: Requirements 9.5**
    #[test]
    fn p9_filtro_por_tipo_retorna_somente_ativos_do_tipo(
        ativos in common::lista_ativos(),
        tipo in common::tipo_ativo(),
    ) {
        let esperados: Vec<Uuid> = ativos
            .iter()
            .filter(|a| a.tipo == tipo)
            .map(|a| a.id)
            .collect();

        let filtrados = filtrar_por_tipo(ativos.clone(), Some(tipo));

        // Todos os retornados são do tipo informado.
        prop_assert!(filtrados.iter().all(|a| a.tipo == tipo));
        // Nenhum ativo do tipo foi omitido (e a ordem relativa é preservada).
        let ids: Vec<Uuid> = filtrados.iter().map(|a| a.id).collect();
        prop_assert_eq!(ids, esperados);
    }

    // Feature: rust-investment-portfolio, Property 9: Filtro por tipo retorna somente ativos do tipo informado
    // **Validates: Requirements 9.5**
    #[test]
    fn p9_sem_tipo_nao_filtra(ativos in common::lista_ativos()) {
        let ids_originais: Vec<Uuid> = ativos.iter().map(|a| a.id).collect();
        let filtrados = filtrar_por_tipo(ativos, None);
        let ids: Vec<Uuid> = filtrados.iter().map(|a| a.id).collect();
        prop_assert_eq!(ids, ids_originais);
    }
}
