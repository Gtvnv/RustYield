use proptest::prelude::*;
use rustyield::models::AtivoFormInput;
use rustyield::validation::ativo::{normalizar_nome, validar_ativo, NomeAtivoExistente};
use uuid::Uuid;

/// Nome não vazio, sem espaços nas extremidades, até 100 caracteres.
fn nome_base() -> impl Strategy<Value = String> {
    "[A-Za-z0-9]([A-Za-z0-9 ]{0,60}[A-Za-z0-9])?"
}

fn espacos() -> impl Strategy<Value = String> {
    "[ \t]{0,5}"
}

/// Aplica variação de caixa por caractere.
fn varia_caixa(s: &str, flags: &[bool]) -> String {
    s.chars()
        .enumerate()
        .map(|(i, c)| {
            if flags.get(i).copied().unwrap_or(false) {
                c.to_ascii_uppercase()
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect()
}

fn entrada(nome: String) -> AtivoFormInput {
    AtivoFormInput {
        nome,
        tipo: "Acao".into(),
        quantidade: "10".into(),
        preco_medio: "10,00".into(),
        valor_atual: "".into(),
        data_aquisicao: "2020-01-01".into(),
    }
}

fn duplicado(
    r: &Result<rustyield::models::AtivoValidado, rustyield::error::ErrosValidacao>,
) -> bool {
    matches!(r, Err(e) if e.mensagem_do_campo("nome")
        == Some(rustyield::validation::ativo::MSG_NOME_DUPLICADO))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    // Feature: rust-investment-portfolio, Property 14: Normalização de nome de ativo é consistente para checagem de duplicidade
    // **Validates: Requirements 4.7, 5.8**
    #[test]
    fn nomes_que_diferem_por_caixa_e_bordas_sao_duplicados(
        base in nome_base(),
        flags_a in proptest::collection::vec(any::<bool>(), 0..80),
        flags_b in proptest::collection::vec(any::<bool>(), 0..80),
        pre_a in espacos(), pos_a in espacos(),
        pre_b in espacos(), pos_b in espacos(),
    ) {
        let a = format!("{pre_a}{}{pos_a}", varia_caixa(&base, &flags_a));
        let b = format!("{pre_b}{}{pos_b}", varia_caixa(&base, &flags_b));

        prop_assert_eq!(normalizar_nome(&a), normalizar_nome(&b));

        let existente = NomeAtivoExistente { id: Uuid::new_v4(), nome: a };
        let r = validar_ativo(&entrada(b), std::slice::from_ref(&existente), None);
        prop_assert!(duplicado(&r), "esperava duplicidade: {:?}", r);

        // Editando o próprio registro não há conflito.
        let r = validar_ativo(&entrada(existente.nome.clone()), std::slice::from_ref(&existente), Some(existente.id));
        prop_assert!(!duplicado(&r));
    }

    // Feature: rust-investment-portfolio, Property 14: Normalização de nome de ativo é consistente para checagem de duplicidade
    // **Validates: Requirements 4.7, 5.8**
    #[test]
    fn nomes_distintos_apos_normalizacao_nao_sao_duplicados(
        a in nome_base(),
        b in nome_base(),
        pre in espacos(), pos in espacos(),
    ) {
        prop_assume!(normalizar_nome(&a) != normalizar_nome(&b));

        let existente = NomeAtivoExistente { id: Uuid::new_v4(), nome: a };
        let r = validar_ativo(&entrada(format!("{pre}{b}{pos}")), &[existente], None);
        prop_assert!(!duplicado(&r), "não deveria ser duplicado: {:?}", r);
    }
}
