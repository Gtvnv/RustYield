//! Emissão/verificação de JWT e hash de senha.

pub mod middleware;

use std::time::{SystemTime, UNIX_EPOCH};

use jwt_simple::prelude::*;
use thiserror::Error;
use uuid::Uuid;

/// Validade do JWT em segundos (24 horas).
pub const JWT_VALIDADE_SEGUNDOS: u64 = 86_400;

/// Erros de autenticação. Não diferenciam o motivo ao usuário final.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum AuthError {
    #[error("token inválido")]
    TokenInvalido,
    #[error("token expirado")]
    TokenExpirado,
    #[error("erro ao emitir token: {0}")]
    Emissao(String),
}

/// Claims do JWT de sessão. `exp` e `iat` em segundos desde a epoch Unix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claims {
    pub sub: Uuid,
    pub exp: u64,
    pub iat: u64,
}

/// Gera hash Argon2 da senha com salt aleatório por chamada.
pub fn hash_senha(senha: &str) -> String {
    password_auth::generate_hash(senha)
}

/// Verifica a senha contra o hash. Hash malformado resulta em `false`.
pub fn verificar_senha(senha: &str, hash: &str) -> bool {
    password_auth::verify_password(senha, hash).is_ok()
}

fn agora_segundos() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Emite JWT HS256 com `exp = iat + 86400`.
pub fn emitir_jwt(user_id: Uuid, segredo: &str) -> Result<String, AuthError> {
    emitir_jwt_em(user_id, segredo, agora_segundos())
}

fn emitir_jwt_em(user_id: Uuid, segredo: &str, iat: u64) -> Result<String, AuthError> {
    let chave = HS256Key::from_bytes(segredo.as_bytes());
    let claims = JWTClaims {
        issued_at: Some(Duration::from_secs(iat)),
        expires_at: Some(Duration::from_secs(iat + JWT_VALIDADE_SEGUNDOS)),
        invalid_before: None,
        issuer: None,
        subject: Some(user_id.to_string()),
        audiences: None,
        jwt_id: None,
        nonce: None,
        custom: NoCustomClaims {},
    };
    chave
        .authenticate(claims)
        .map_err(|e| AuthError::Emissao(e.to_string()))
}

/// Verifica assinatura, expiração e formato do token.
pub fn verificar_jwt(token: &str, segredo: &str) -> Result<Claims, AuthError> {
    let chave = HS256Key::from_bytes(segredo.as_bytes());
    let opcoes = VerificationOptions {
        time_tolerance: Some(Duration::from_secs(0)),
        accept_future: true,
        ..Default::default()
    };
    let claims = chave
        .verify_token::<NoCustomClaims>(token, Some(opcoes))
        .map_err(|e| {
            if e.to_string().to_lowercase().contains("expired") {
                AuthError::TokenExpirado
            } else {
                AuthError::TokenInvalido
            }
        })?;

    let sub = claims
        .subject
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or(AuthError::TokenInvalido)?;
    let iat = claims.issued_at.ok_or(AuthError::TokenInvalido)?.as_secs();
    let exp = claims.expires_at.ok_or(AuthError::TokenInvalido)?.as_secs();
    Ok(Claims { sub, exp, iat })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEGREDO: &str = "segredo-de-teste-com-tamanho-suficiente";

    #[test]
    fn hash_difere_entre_chamadas_e_verifica() {
        let h1 = hash_senha("Senha123");
        let h2 = hash_senha("Senha123");
        assert_ne!(h1, h2);
        assert!(verificar_senha("Senha123", &h1));
        assert!(verificar_senha("Senha123", &h2));
        assert!(!verificar_senha("Outra", &h1));
        assert!(!verificar_senha("Senha123", "hash-invalido"));
    }

    #[test]
    fn jwt_valido_round_trip_com_expiracao_de_86400s() {
        let id = Uuid::new_v4();
        let token = emitir_jwt(id, SEGREDO).unwrap();
        let c = verificar_jwt(&token, SEGREDO).unwrap();
        assert_eq!(c.sub, id);
        assert_eq!(c.exp - c.iat, 86_400);
    }

    #[test]
    fn jwt_assinatura_invalida_e_rejeitado() {
        let token = emitir_jwt(Uuid::new_v4(), SEGREDO).unwrap();
        assert!(verificar_jwt(&token, "outro-segredo-completamente-diferente").is_err());
        let mut adulterado = token.clone();
        let ultimo = adulterado.pop().unwrap();
        adulterado.push(if ultimo == 'A' { 'B' } else { 'A' });
        assert!(verificar_jwt(&adulterado, SEGREDO).is_err());
    }

    #[test]
    fn jwt_expirado_e_rejeitado() {
        let iat = agora_segundos() - JWT_VALIDADE_SEGUNDOS - 10;
        let token = emitir_jwt_em(Uuid::new_v4(), SEGREDO, iat).unwrap();
        assert_eq!(
            verificar_jwt(&token, SEGREDO),
            Err(AuthError::TokenExpirado)
        );
    }

    #[test]
    fn jwt_malformado_e_rejeitado() {
        assert!(verificar_jwt("", SEGREDO).is_err());
        assert!(verificar_jwt("abc", SEGREDO).is_err());
        assert!(verificar_jwt("a.b.c", SEGREDO).is_err());
    }
}
