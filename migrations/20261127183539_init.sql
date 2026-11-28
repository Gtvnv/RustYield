-- Versão inicial do esquema (equivalente à base de referência):
-- usuários e ativos com apenas nome e valor unitário.

CREATE TABLE usuarios (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    nome_usuario TEXT        NOT NULL,
    senha_hash   TEXT        NOT NULL,
    criado_em    TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Unicidade do nome de usuário sem diferenciar maiúsculas de minúsculas.
CREATE UNIQUE INDEX usuarios_nome_usuario_lower_idx
    ON usuarios (LOWER(nome_usuario));

CREATE TABLE ativos (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id        UUID          NOT NULL REFERENCES usuarios (id) ON DELETE CASCADE,
    nome           TEXT          NOT NULL,
    valor_unitario NUMERIC(14,2) NOT NULL
);

CREATE INDEX ativos_user_id_idx ON ativos (user_id);
