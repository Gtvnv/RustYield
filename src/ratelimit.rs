//! Limitador em memória de tentativas de login (janela deslizante).
//!
//! A chave é o nome de usuário normalizado (`trim` + minúsculas). O IP do
//! cliente não é usado: ele exigiria `ConnectInfo` no servidor e não está
//! disponível nos testes com `oneshot`. Consequência: um atacante pode bloquear
//! temporariamente um nome de usuário conhecido. O estado é por processo e se
//! perde na reinicialização.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Máximo de falhas dentro da janela antes de bloquear.
pub const MAX_FALHAS: usize = 5;
/// Tamanho da janela deslizante (15 minutos).
pub const JANELA: Duration = Duration::from_secs(15 * 60);
/// Número de chaves a partir do qual cada registro dispara a limpeza geral.
const LIMITE_LIMPEZA: usize = 1024;

/// Fonte de tempo injetável.
pub trait Relogio: Send + Sync {
    fn agora(&self) -> Instant;
}

/// Relógio real.
pub struct RelogioSistema;

impl Relogio for RelogioSistema {
    fn agora(&self) -> Instant {
        Instant::now()
    }
}

/// Relógio manual para testes.
pub struct RelogioManual {
    base: Instant,
    deslocamento: Mutex<Duration>,
}

impl RelogioManual {
    pub fn new() -> Self {
        Self {
            base: Instant::now(),
            deslocamento: Mutex::new(Duration::ZERO),
        }
    }

    pub fn avancar(&self, d: Duration) {
        *self.deslocamento.lock().unwrap() += d;
    }
}

impl Default for RelogioManual {
    fn default() -> Self {
        Self::new()
    }
}

impl Relogio for RelogioManual {
    fn agora(&self) -> Instant {
        self.base + *self.deslocamento.lock().unwrap()
    }
}

/// Limitador de falhas de login. Clonar compartilha o mesmo estado.
#[derive(Clone)]
pub struct LimitadorLogin {
    falhas: Arc<Mutex<HashMap<String, VecDeque<Instant>>>>,
    relogio: Arc<dyn Relogio>,
    max: usize,
    janela: Duration,
}

impl Default for LimitadorLogin {
    fn default() -> Self {
        Self::new()
    }
}

impl LimitadorLogin {
    /// Limitador padrão: 5 falhas em 15 minutos, relógio do sistema.
    pub fn new() -> Self {
        Self::com_relogio(Arc::new(RelogioSistema), MAX_FALHAS, JANELA)
    }

    pub fn com_relogio(relogio: Arc<dyn Relogio>, max: usize, janela: Duration) -> Self {
        Self {
            falhas: Arc::default(),
            relogio,
            max,
            janela,
        }
    }

    /// Normaliza o nome de usuário para uso como chave.
    pub fn normalizar(nome: &str) -> String {
        nome.trim().to_lowercase()
    }

    fn podar(fila: &mut VecDeque<Instant>, agora: Instant, janela: Duration) {
        while let Some(&t) = fila.front() {
            if agora.saturating_duration_since(t) >= janela {
                fila.pop_front();
            } else {
                break;
            }
        }
    }

    /// Indica se a chave está bloqueada no momento.
    pub fn bloqueado(&self, nome: &str) -> bool {
        let chave = Self::normalizar(nome);
        let agora = self.relogio.agora();
        let mut mapa = self.falhas.lock().unwrap();
        match mapa.get_mut(&chave) {
            Some(fila) => {
                Self::podar(fila, agora, self.janela);
                if fila.is_empty() {
                    mapa.remove(&chave);
                    false
                } else {
                    fila.len() >= self.max
                }
            }
            None => false,
        }
    }

    /// Registra uma falha de login. Retorna `true` se esta falha atingiu o limite.
    pub fn registrar_falha(&self, nome: &str) -> bool {
        let chave = Self::normalizar(nome);
        let agora = self.relogio.agora();
        let mut mapa = self.falhas.lock().unwrap();
        if mapa.len() >= LIMITE_LIMPEZA {
            Self::limpar_mapa(&mut mapa, agora, self.janela);
        }
        let fila = mapa.entry(chave).or_default();
        Self::podar(fila, agora, self.janela);
        // Falhas durante o bloqueio não estendem a janela além do limite.
        if fila.len() < self.max {
            fila.push_back(agora);
        }
        fila.len() >= self.max
    }

    /// Zera o contador da chave (login bem-sucedido).
    pub fn registrar_sucesso(&self, nome: &str) {
        self.falhas.lock().unwrap().remove(&Self::normalizar(nome));
    }

    /// Remove entradas cujas falhas todas já expiraram.
    pub fn limpar_expirados(&self) {
        let agora = self.relogio.agora();
        Self::limpar_mapa(&mut self.falhas.lock().unwrap(), agora, self.janela);
    }

    fn limpar_mapa(
        mapa: &mut HashMap<String, VecDeque<Instant>>,
        agora: Instant,
        janela: Duration,
    ) {
        mapa.retain(|_, fila| {
            Self::podar(fila, agora, janela);
            !fila.is_empty()
        });
    }

    /// Número de chaves armazenadas (útil em testes).
    pub fn tamanho(&self) -> usize {
        self.falhas.lock().unwrap().len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limitador() -> (LimitadorLogin, Arc<RelogioManual>) {
        let r = Arc::new(RelogioManual::new());
        (
            LimitadorLogin::com_relogio(r.clone(), MAX_FALHAS, JANELA),
            r,
        )
    }

    #[test]
    fn bloqueia_apos_cinco_falhas() {
        let (l, _) = limitador();
        for _ in 0..4 {
            assert!(!l.registrar_falha("ana"));
            assert!(!l.bloqueado("ana"));
        }
        assert!(l.registrar_falha("ana"));
        assert!(l.bloqueado("ana"));
    }

    #[test]
    fn chave_e_normalizada() {
        let (l, _) = limitador();
        for _ in 0..5 {
            l.registrar_falha("  ANA ");
        }
        assert!(l.bloqueado("ana"));
        assert!(!l.bloqueado("bia"));
    }

    #[test]
    fn sucesso_zera_contador() {
        let (l, _) = limitador();
        for _ in 0..4 {
            l.registrar_falha("ana");
        }
        l.registrar_sucesso("Ana");
        assert!(!l.registrar_falha("ana"));
        assert!(!l.bloqueado("ana"));
    }

    #[test]
    fn janela_desliza_e_desbloqueia() {
        let (l, r) = limitador();
        for _ in 0..5 {
            l.registrar_falha("ana");
        }
        assert!(l.bloqueado("ana"));
        r.avancar(JANELA - Duration::from_secs(1));
        assert!(l.bloqueado("ana"));
        r.avancar(Duration::from_secs(1));
        assert!(!l.bloqueado("ana"));
    }

    #[test]
    fn falhas_antigas_saem_da_janela_gradualmente() {
        let (l, r) = limitador();
        l.registrar_falha("ana");
        r.avancar(Duration::from_secs(10 * 60));
        for _ in 0..4 {
            l.registrar_falha("ana");
        }
        assert!(l.bloqueado("ana"));
        r.avancar(Duration::from_secs(5 * 60)); // a primeira falha expira
        assert!(!l.bloqueado("ana"));
    }

    #[test]
    fn limpeza_remove_entradas_expiradas() {
        let (l, r) = limitador();
        l.registrar_falha("ana");
        l.registrar_falha("bia");
        assert_eq!(l.tamanho(), 2);
        r.avancar(JANELA);
        l.limpar_expirados();
        assert_eq!(l.tamanho(), 0);
    }

    #[test]
    fn clones_compartilham_estado() {
        let (l, _) = limitador();
        let c = l.clone();
        for _ in 0..5 {
            c.registrar_falha("ana");
        }
        assert!(l.bloqueado("ana"));
    }
}
