use proptest::prelude::*;
use rustyield::finance::{
    paginar, parse_pagina, AVISO_PAGINA_FORA_DO_INTERVALO, AVISO_PAGINA_INVALIDA,
};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    // Feature: rust-investment-portfolio, Property 15: Paginação cobre a lista sem repetição
    // **Validates: Requirements 7.2, 11.3**
    #[test]
    fn p15_paginacao_cobre_a_lista_sem_repeticao(
        n in 0usize..200,
        tamanho in 1usize..30,
        pedida in 0usize..50,
    ) {
        let itens: Vec<usize> = (0..n).collect();
        let total = n.div_ceil(tamanho).max(1);

        let mut concatenado = Vec::new();
        for p in 1..=total {
            let pg = paginar(itens.clone(), p, tamanho);
            prop_assert!(pg.itens.len() <= tamanho);
            prop_assert_eq!(pg.total_paginas, total);
            prop_assert_eq!(pg.pagina, p);
            prop_assert!(pg.aviso.is_none());
            concatenado.extend(pg.itens);
        }
        prop_assert_eq!(concatenado, itens.clone());

        // Qualquer página pedida resulta em página efetiva válida.
        let pg = paginar(itens, pedida, tamanho);
        prop_assert!(pg.pagina >= 1 && pg.pagina <= pg.total_paginas);
        prop_assert!(pg.itens.len() <= tamanho);
        prop_assert_eq!(pg.aviso.is_some(), pedida > total);
    }
}

#[test]
fn paginar_fora_do_intervalo_usa_a_ultima_pagina() {
    let pg = paginar((0..45).collect::<Vec<_>>(), 999, 20);
    assert_eq!(pg.pagina, 3);
    assert_eq!(pg.itens, (40..45).collect::<Vec<_>>());
    assert_eq!(pg.aviso, Some(AVISO_PAGINA_FORA_DO_INTERVALO));
}

#[test]
fn paginar_lista_vazia_tem_uma_pagina() {
    let pg = paginar(Vec::<u8>::new(), 1, 20);
    assert_eq!((pg.pagina, pg.total_paginas, pg.itens.len()), (1, 1, 0));
    assert!(pg.aviso.is_none());
}

#[test]
fn parse_pagina_casos() {
    assert_eq!(parse_pagina(None), (1, None));
    assert_eq!(parse_pagina(Some("")), (1, None));
    assert_eq!(parse_pagina(Some("7")), (7, None));
    assert_eq!(parse_pagina(Some("0")), (1, Some(AVISO_PAGINA_INVALIDA)));
    assert_eq!(parse_pagina(Some("abc")), (1, Some(AVISO_PAGINA_INVALIDA)));
    assert_eq!(parse_pagina(Some("-2")), (1, Some(AVISO_PAGINA_INVALIDA)));
    assert_eq!(
        parse_pagina(Some("99999999999999999999999")),
        (usize::MAX, None)
    );
}
