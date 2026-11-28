//! Testes unitários da API pública de autenticação e CSRF.
//! Validates: Requirements 3.7, 3.9, 11.5, 11.7

use jwt_simple::prelude::*;
use rustyield::auth::middleware::{gerar_token_csrf, validar_token_csrf};
use rustyield::auth::{emitir_jwt, hash_senha, verificar_jwt, verificar_senha, AuthError};
use rustyield::error::AppError;
use uuid::Uuid;

const SEGREDO: &str = "segredo-de-teste-com-tamanho-suficiente";

fn agora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

// ---------- Hash de senha ----------

#[test]
fn hash_da_mesma_senha_gera_valores_diferentes() {
    let h1 = hash_senha("Senha123");
    let h2 = hash_senha("Senha123");
    assert_ne!(h1, h2);
}

#[test]
fn verificar_senha_aceita_correta_e_rejeita_incorreta() {
    let h = hash_senha("Senha123");
    assert!(verificar_senha("Senha123", &h));
    assert!(!verificar_senha("senha123", &h));
    assert!(!verificar_senha("", &h));
}

// ---------- JWT ----------

#[test]
fn jwt_novo_e_valido_com_validade_de_86400s() {
    let id = Uuid::new_v4();
    let token = emitir_jwt(id, SEGREDO).unwrap();
    let claims = verificar_jwt(&token, SEGREDO).unwrap();
    assert_eq!(claims.sub, id);
    assert_eq!(claims.exp - claims.iat, 86_400);
}

#[test]
fn jwt_com_assinatura_adulterada_e_rejeitado() {
    let token = emitir_jwt(Uuid::new_v4(), SEGREDO).unwrap();
    let (cabecalho_payload, assinatura) = token.rsplit_once('.').unwrap();
    // Altera o primeiro caractere da assinatura (o último contém bits de padding).
    let mut chars: Vec<char> = assinatura.chars().collect();
    chars[0] = if chars[0] == 'A' { 'B' } else { 'A' };
    let adulterado = format!("{cabecalho_payload}.{}", chars.into_iter().collect::<String>());
    assert!(verificar_jwt(&adulterado, SEGREDO).is_err());
    // Segredo diferente também invalida a assinatura.
    assert!(verificar_jwt(&token, "outro-segredo-completamente-diferente").is_err());
}

#[test]
fn jwt_expirado_e_rejeitado() {
    let id = Uuid::new_v4();
    let iat = agora() - 86_400 - 60;
    let claims = JWTClaims {
        issued_at: Some(Duration::from_secs(iat)),
        expires_at: Some(Duration::from_secs(iat + 86_400)),
        invalid_before: None,
        issuer: None,
        subject: Some(id.to_string()),
        audiences: None,
        jwt_id: None,
        nonce: None,
        custom: NoCustomClaims {},
    };
    let token = HS256Key::from_bytes(SEGREDO.as_bytes())
        .authenticate(claims)
        .unwrap();
    assert_eq!(verificar_jwt(&token, SEGREDO), Err(AuthError::TokenExpirado));
}

#[test]
fn jwt_malformado_e_rejeitado() {
    for ruim in ["", "abc", "a.b.c", "..", "a.b.c.d"] {
        assert!(verificar_jwt(ruim, SEGREDO).is_err(), "{ruim:?}");
    }
}

// ---------- CSRF ----------

#[test]
fn csrf_e_deterministico_para_o_mesmo_jwt() {
    let jwt = emitir_jwt(Uuid::new_v4(), SEGREDO).unwrap();
    let t1 = gerar_token_csrf(&jwt, SEGREDO).unwrap();
    let t2 = gerar_token_csrf(&jwt, SEGREDO).unwrap();
    assert_eq!(t1, t2);
    assert!(validar_token_csrf(&jwt, SEGREDO, &t1).is_ok());
}

#[test]
fn csrf_difere_entre_sessoes() {
    let jwt_a = emitir_jwt(Uuid::new_v4(), SEGREDO).unwrap();
    let jwt_b = emitir_jwt(Uuid::new_v4(), SEGREDO).unwrap();
    let ta = gerar_token_csrf(&jwt_a, SEGREDO).unwrap();
    let tb = gerar_token_csrf(&jwt_b, SEGREDO).unwrap();
    assert_ne!(ta, tb);
    assert!(matches!(
        validar_token_csrf(&jwt_a, SEGREDO, &tb),
        Err(AppError::NaoAutorizado)
    ));
}

#[test]
fn csrf_rejeita_token_vazio_ou_alterado() {
    let jwt = emitir_jwt(Uuid::new_v4(), SEGREDO).unwrap();
    let token = gerar_token_csrf(&jwt, SEGREDO).unwrap();
    let mut alterado = token.clone();
    let ultimo = alterado.pop().unwrap();
    alterado.push(if ultimo == '0' { '1' } else { '0' });
    for ruim in ["", alterado.as_str()] {
        assert!(matches!(
            validar_token_csrf(&jwt, SEGREDO, ruim),
            Err(AppError::NaoAutorizado)
        ));
    }
}
