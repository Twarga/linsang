/* ABI 1. Compile against the same llama.h used to build libllama. */
#include <llama.h>
#include <limits.h>
#include <stdlib.h>
#include <string.h>

enum { BATCH = 128 };
typedef struct llama_model ls_model;
typedef struct llama_adapter_lora ls_lora;
typedef struct {
    struct llama_context *raw;
    int32_t vocab, embd, capacity;
    int32_t last_n;
    int32_t embeddings_on;
    float *embd_mean;
} ls_ctx;

int32_t ls_abi_version(void) { return 1; }
void ls_init(void) { llama_backend_init(); }
void ls_shutdown(void) { llama_backend_free(); }

int32_t ls_supports_gpu_offload(void) {
    return llama_supports_gpu_offload() ? 1 : 0;
}

ls_model *ls_model_load(const char *path, int32_t layers) {
    if (!path) return NULL;
    struct llama_model_params p = llama_model_default_params();
    p.n_gpu_layers = layers;
    if (layers == 0) {
        /* Keep mmap without duplicating ~682 MiB of Q4_K weights into CPU_REPACK heap. */
        p.use_extra_bufts = false;
    }
    return llama_model_load_from_file(path, p);
}

void ls_model_free(ls_model *m) {
    if (m) llama_model_free(m);
}

int32_t ls_n_vocab(ls_model *m) {
    const struct llama_vocab *v = m ? llama_model_get_vocab(m) : NULL;
    return v ? llama_vocab_n_tokens(v) : 0;
}

int32_t ls_n_embd(ls_model *m) {
    return m ? llama_model_n_embd(m) : 0;
}

ls_ctx *ls_ctx_new(ls_model *m, int32_t capacity, int32_t threads) {
    if (!m || capacity <= 0 || threads <= 0) return NULL;
    struct llama_context_params p = llama_context_default_params();
    p.n_ctx = capacity;
    p.n_threads = p.n_threads_batch = threads;
    p.n_batch = p.n_ubatch = BATCH;
    p.n_seq_max = 1;
    p.pooling_type = LLAMA_POOLING_TYPE_NONE;
    p.embeddings = false;
    ls_ctx *c = calloc(1, sizeof *c);
    if (!c) return NULL;
    c->raw = llama_init_from_model(m, p);
    if (!c->raw) {
        free(c);
        return NULL;
    }
    c->capacity = capacity;
    c->vocab = ls_n_vocab(m);
    c->embd = ls_n_embd(m);
    c->embd_mean = c->embd > 0 ? calloc((size_t)c->embd, sizeof(float)) : NULL;
    if (!c->embd_mean) {
        llama_free(c->raw);
        free(c);
        return NULL;
    }
    return c;
}

void ls_ctx_free(ls_ctx *c) {
    if (c) {
        llama_free(c->raw);
        free(c->embd_mean);
        free(c);
    }
}

int32_t ls_special_tokens(ls_model *m, int32_t *bos, int32_t *eos, int32_t *eot) {
    const struct llama_vocab *v = m ? llama_model_get_vocab(m) : NULL;
    if (!v || !bos || !eos || !eot) return -1;
    *bos = llama_vocab_bos(v);
    *eos = llama_vocab_eos(v);
    *eot = llama_vocab_eot(v);
    return 0;
}

int32_t ls_token_info(ls_model *m, int32_t tok, char *buf, int32_t cap,
                      int32_t *eog, int32_t *control) {
    if (!buf || cap <= 0 || !eog || !control || tok < 0 || tok >= ls_n_vocab(m))
        return -1;
    const struct llama_vocab *v = llama_model_get_vocab(m);
    *eog = llama_vocab_is_eog(v, tok);
    *control = llama_vocab_is_control(v, tok);
    bool special = *control || *eog || tok == llama_vocab_bos(v)
        || tok == llama_vocab_eos(v) || tok == llama_vocab_eot(v);
    int32_t n = llama_token_to_piece(v, tok, buf, cap, 0, special);
    if (n != 0) return n;
    const char *text = llama_vocab_get_text(v, tok);
    if (!text) return -1;
    size_t len = strlen(text);
    if (len > (size_t)cap) return -1;
    memcpy(buf, text, len);
    return (int32_t)len;
}

int32_t ls_tokenize(ls_model *m, const char *text, int32_t len, int32_t *out,
                    int32_t cap, int32_t add, int32_t parse) {
    const struct llama_vocab *v = m ? llama_model_get_vocab(m) : NULL;
    if (!v || !text || len < 0 || !out || cap <= 0) return -1;
    return llama_tokenize(v, text, len, out, cap, add != 0, parse != 0);
}

ls_lora *ls_lora_load(ls_model *m, const char *path) {
    return m && path ? llama_adapter_lora_init(m, path) : NULL;
}

void ls_lora_free(ls_lora *a) {
    if (a) llama_adapter_lora_free(a);
}

int32_t ls_lora_apply(ls_ctx *c, ls_lora **a, float *scales, int32_t count) {
    if (!c || count < 0 || (count && (!a || !scales))) return -1;
    for (int32_t i = 0; i < count; ++i)
        if (!a[i]) return -1;
    if (!count) return llama_set_adapters_lora(c->raw, NULL, 0, NULL);
    return llama_set_adapters_lora(c->raw, a, count, scales);
}

int32_t ls_decode_tokens(ls_ctx *c, const int32_t *tokens, int32_t n, int32_t pos) {
    if (!c || !tokens || n <= 0 || pos < 0 || n > c->capacity - pos) return -1;
    for (int32_t i = 0; i < n; ++i)
        if (tokens[i] < 0 || tokens[i] >= c->vocab) return -1;
    struct llama_batch b = llama_batch_init(BATCH, 0, 1);
    int32_t rc = 0;
    for (int32_t off = 0; off < n; off += b.n_tokens) {
        b.n_tokens = n - off > BATCH ? BATCH : n - off;
        for (int32_t i = 0; i < b.n_tokens; ++i) {
            b.token[i] = tokens[off + i];
            b.pos[i] = pos + off + i;
            b.n_seq_id[i] = 1;
            b.seq_id[i][0] = 0;
            b.logits[i] = c->embeddings_on ? true : (off + i == n - 1);
        }
        rc = llama_decode(c->raw, b);
        if (rc) break;
        c->last_n = b.n_tokens;
    }
    llama_batch_free(b);
    return rc;
}

const float *ls_get_logits(ls_ctx *c, int32_t *n) {
    if (!c || !n) return NULL;
    *n = c->vocab;
    return llama_get_logits_ith(c->raw, -1);
}

void ls_set_embeddings(ls_ctx *c, int32_t enabled) {
    if (c) {
        c->embeddings_on = enabled != 0;
        llama_set_embeddings(c->raw, c->embeddings_on != 0);
    }
}

const float *ls_get_embeddings(ls_ctx *c, int32_t *n) {
    if (!c || !n) return NULL;
    *n = c->embd;
    if (c->embeddings_on && c->last_n > 0 && c->last_n <= BATCH && c->embd_mean) {
        memset(c->embd_mean, 0, (size_t)c->embd * sizeof(float));
        for (int32_t t = 0; t < c->last_n; ++t) {
            const float *row = llama_get_embeddings_ith(c->raw, t);
            if (!row) return llama_get_embeddings_ith(c->raw, -1);
            for (int32_t j = 0; j < c->embd; ++j) {
                c->embd_mean[j] += row[j];
            }
        }
        float inv = 1.0f / (float)c->last_n;
        for (int32_t j = 0; j < c->embd; ++j) {
            c->embd_mean[j] *= inv;
        }
        return c->embd_mean;
    }
    return llama_get_embeddings_ith(c->raw, -1);
}

size_t ls_state_size(ls_ctx *c) {
    return c ? llama_state_seq_get_size(c->raw, 0) : 0;
}

size_t ls_state_save(ls_ctx *c, uint8_t *dst, size_t cap) {
    if (!c || !dst || !cap || cap < ls_state_size(c)) return 0;
    size_t n = llama_state_seq_get_data(c->raw, dst, cap, 0);
    return n <= cap ? n : 0;
}

int32_t ls_state_restore(ls_ctx *c, const uint8_t *src, size_t len) {
    if (!c || !src || !len) return -1;
    return llama_state_seq_set_data(c->raw, src, len, 0) == len ? 0 : -1;
}

void ls_memory_clear(ls_ctx *c) {
    if (c) {
        c->last_n = 0;
        llama_memory_t mem = llama_get_memory(c->raw);
        if (mem) llama_memory_clear(mem, true);
    }
}
