//! Testes unitários das regras de validação (Requirements 2 e 5).
//! **Validates: Requirements 12.2, 2.1, 2.3, 2.4, 5.3, 5.4, 5.5, 5.6, 5.7, 5.8, 5.9**

use chrono::NaiveDate;
use rustyield::models::{AtivoFormInput, LoginInput, NovoUsuarioInput, TipoAtivo};
use rustyield::validation::ativo::{validar_ativo, validar_ativo_em, NomeAtivoExistente};
use rustyield::validation::usuario::{validar_cadastro_usuario, validar_login};
use uuid::Uuid;

fn hoje() -> NaiveDate {
    NaiveDate::from_ymd_opt(2025, 6, 15).unwrap()
}

fn cadastro(nome: &str, senha: &str) -> NovoUsuarioInput {
    NovoUsuarioInput {
        nome_usuario: nome.into(),
        senha: senha.into(),
        confirmacao_senha: senha.into(),
    }
}

fn form() -> AtivoFormInput {
    AtivoFormInput {
        nome: "PETR4".into(),
        tipo: "Acao".into(),
        quantidade: "10,5".into(),
        preco_medio: "30.25".into(),
        valor_atual: "35,10".into(),
        data_aquisicao: "2025-01-10".into(),
    }
}

fn erro_de(input: &AtivoFormInput) -> rustyield::error::ErrosValidacao {
    validar_ativo_em(input, &[], None, hoje()).unwrap_err()
}

// ---------- Requirement 2 ----------

#[test]
fn cadastro_valido_req_2_1() {
    assert!(validar_cadastro_usuario(&cadastro("ana", "senha123")).is_ok());
    assert!(validar_cadastro_usuario(&cadastro(&"a".repeat(32), &"s".repeat(128))).is_ok());
}

#[test]
fn cadastro_nome_invalido_identifica_campo_req_2_3() {
    for nome in ["ab", "", &"a".repeat(33)] {
        let e = validar_cadastro_usuario(&cadastro(nome, "senha123")).unwrap_err();
        let m = e
            .mensagem_do_campo("nome_usuario")
            .expect("erro em nome_usuario");
        assert!(m.contains('3') && m.contains("32"));
        assert!(e.mensagem_do_campo("senha").is_none());
    }
}

#[test]
fn cadastro_senha_invalida_identifica_campo_req_2_4() {
    for senha in ["1234567", "", &"s".repeat(129)] {
        let e = validar_cadastro_usuario(&cadastro("ana", senha)).unwrap_err();
        let m = e.mensagem_do_campo("senha").expect("erro em senha");
        assert!(m.contains('8') && m.contains("128"));
        assert!(e.mensagem_do_campo("nome_usuario").is_none());
    }
}

#[test]
fn cadastro_acumula_erros_de_nome_e_senha() {
    let e = validar_cadastro_usuario(&cadastro("ab", "curta")).unwrap_err();
    assert!(e.mensagem_do_campo("nome_usuario").is_some());
    assert!(e.mensagem_do_campo("senha").is_some());
}

#[test]
fn login_valido_e_invalido() {
    let ok = LoginInput {
        nome_usuario: "ana".into(),
        senha: "x".into(),
    };
    assert!(validar_login(&ok).is_ok());
    let ruim = LoginInput {
        nome_usuario: "".into(),
        senha: "a".repeat(257),
    };
    let e = validar_login(&ruim).unwrap_err();
    assert!(e.mensagem_do_campo("nome_usuario").is_some());
    assert!(e.mensagem_do_campo("senha").is_some());
}

// ---------- Requirement 5.3 (nome) ----------

#[test]
fn nome_valido_req_5_3() {
    let v = validar_ativo_em(&form(), &[], None, hoje()).unwrap();
    assert_eq!(v.nome, "PETR4");
    assert_eq!(v.tipo, TipoAtivo::Acao);
}

#[test]
fn nome_invalido_identifica_campo_req_5_3() {
    for nome in ["", "   ", &"a".repeat(101)] {
        let mut i = form();
        i.nome = nome.into();
        let e = erro_de(&i);
        assert!(e.mensagem_do_campo("nome").is_some(), "nome={nome:?}");
        assert_eq!(e.0.len(), 1);
    }
}

// ---------- 5.4 (quantidade) ----------

#[test]
fn quantidade_valida_req_5_4() {
    let mut i = form();
    i.quantidade = "999999999,99999999".into();
    assert!(validar_ativo_em(&i, &[], None, hoje()).is_ok());
}

#[test]
fn quantidade_invalida_identifica_campo_req_5_4() {
    for q in ["", "abc", "0", "-1", "1000000000"] {
        let mut i = form();
        i.quantidade = q.into();
        let e = erro_de(&i);
        assert!(e.mensagem_do_campo("quantidade").is_some(), "q={q:?}");
        assert_eq!(e.0.len(), 1);
    }
}

// ---------- 5.5 (preço médio e valor atual) ----------

#[test]
fn valores_monetarios_validos_req_5_5() {
    let mut i = form();
    i.preco_medio = "0,01".into();
    i.valor_atual = "999999999,99".into();
    assert!(validar_ativo_em(&i, &[], None, hoje()).is_ok());
}

#[test]
fn preco_medio_invalido_identifica_campo_req_5_5() {
    for p in ["", "abc", "0", "-5", "1000000000"] {
        let mut i = form();
        i.preco_medio = p.into();
        let e = erro_de(&i);
        assert!(e.mensagem_do_campo("preco_medio").is_some(), "p={p:?}");
        assert!(e.mensagem_do_campo("valor_atual").is_none());
    }
}

#[test]
fn valor_atual_invalido_identifica_campo_req_5_5() {
    for v in ["abc", "0", "-5", "1000000000"] {
        let mut i = form();
        i.valor_atual = v.into();
        let e = erro_de(&i);
        assert!(e.mensagem_do_campo("valor_atual").is_some(), "v={v:?}");
        assert!(e.mensagem_do_campo("preco_medio").is_none());
    }
}

// ---------- 5.6 (data) ----------

#[test]
fn data_valida_req_5_6() {
    let mut i = form();
    i.data_aquisicao = "2025-06-15".into();
    let v = validar_ativo_em(&i, &[], None, hoje()).unwrap();
    assert_eq!(v.data_aquisicao, hoje());
}

#[test]
fn data_invalida_identifica_campo_req_5_6() {
    for d in ["", "xx", "2025-02-30", "2025-06-16"] {
        let mut i = form();
        i.data_aquisicao = d.into();
        let e = erro_de(&i);
        assert!(e.mensagem_do_campo("data_aquisicao").is_some(), "d={d:?}");
        assert_eq!(e.0.len(), 1);
    }
}

#[test]
fn validar_ativo_usa_data_atual_para_rejeitar_futuro() {
    let mut i = form();
    i.data_aquisicao = "2999-01-01".into();
    let e = validar_ativo(&i, &[], None).unwrap_err();
    assert!(e.mensagem_do_campo("data_aquisicao").is_some());
}

// ---------- 5.7 (tipo) ----------

#[test]
fn tipo_valido_req_5_7() {
    for t in TipoAtivo::todos() {
        let mut i = form();
        i.tipo = t.como_texto().into();
        assert_eq!(validar_ativo_em(&i, &[], None, hoje()).unwrap().tipo, *t);
    }
}

#[test]
fn tipo_invalido_identifica_campo_req_5_7() {
    for t in ["", "Imovel", "acao"] {
        let mut i = form();
        i.tipo = t.into();
        let e = erro_de(&i);
        assert!(e.mensagem_do_campo("tipo").is_some(), "t={t:?}");
        assert_eq!(e.0.len(), 1);
    }
}

// ---------- 5.8 (duplicidade) ----------

#[test]
fn nome_unico_aceito_req_5_8() {
    let outros = [NomeAtivoExistente {
        id: Uuid::new_v4(),
        nome: "VALE3".into(),
    }];
    assert!(validar_ativo_em(&form(), &outros, None, hoje()).is_ok());
}

#[test]
fn nome_duplicado_identifica_campo_nome_req_5_8() {
    let outros = [NomeAtivoExistente {
        id: Uuid::new_v4(),
        nome: "petr4".into(),
    }];
    let e = validar_ativo_em(&form(), &outros, None, hoje()).unwrap_err();
    assert_eq!(
        e.mensagem_do_campo("nome"),
        Some("Já existe um ativo com este nome na sua carteira")
    );
}

// ---------- 5.9 (acúmulo de erros) ----------

#[test]
fn acumula_varios_erros_no_mesmo_envio_req_5_9() {
    let i = AtivoFormInput {
        nome: "PETR4".into(),
        tipo: "".into(),
        quantidade: "0".into(),
        preco_medio: "abc".into(),
        valor_atual: "-1".into(),
        data_aquisicao: "2999-01-01".into(),
    };
    let outros = [NomeAtivoExistente {
        id: Uuid::new_v4(),
        nome: "petr4".into(),
    }];
    let e = validar_ativo_em(&i, &outros, None, hoje()).unwrap_err();
    for c in [
        "nome",
        "tipo",
        "quantidade",
        "preco_medio",
        "valor_atual",
        "data_aquisicao",
    ] {
        assert!(e.mensagem_do_campo(c).is_some(), "faltou erro em {c}");
    }
    assert_eq!(e.0.len(), 6);
}
