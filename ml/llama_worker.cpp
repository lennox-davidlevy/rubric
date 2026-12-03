// Minimal CPU-only NDJSON logit worker over libllama.so for Rubric local-decision
// physics benchmarking and evaluation. Zero autoregressive generation: single-pass
// llama_decode + exact vocab logit readout with copy-on-write prefix pinning
// (`llama_memory_seq_cp`) for both attention (Qwen3) and hybrid recurrent (Qwen3.5).

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <iostream>
#include <string>
#include <sys/resource.h>
#include <unistd.h>
#include <vector>

#include "llama.h"
#include "nlohmann/json.hpp"

using json = nlohmann::json;

static double now_ms() {
    using namespace std::chrono;
    return duration<double, std::milli>(steady_clock::now().time_since_epoch()).count();
}

static double peak_rss_mib() {
    struct rusage ru {};
    getrusage(RUSAGE_SELF, &ru);
    return (double)ru.ru_maxrss / 1024.0;
}

static std::vector<llama_token> tokenize_text(const llama_vocab * vocab, const std::string & text, bool add_special) {
    int n = -llama_tokenize(vocab, text.c_str(), (int)text.size(), nullptr, 0, add_special, true);
    if (n <= 0) return {};
    std::vector<llama_token> toks(n);
    llama_tokenize(vocab, text.c_str(), (int)text.size(), toks.data(), n, add_special, true);
    return toks;
}

static int decode_seq(llama_context * ctx, const std::vector<llama_token> & toks, int pos0, llama_seq_id seq_id, bool logits_last, int chunk_size) {
    int n_total = (int)toks.size();
    for (int off = 0; off < n_total; off += chunk_size) {
        int n = std::min(chunk_size, n_total - off);
        llama_batch batch = llama_batch_init(n, 0, 1);
        for (int i = 0; i < n; ++i) {
            batch.token[i] = toks[off + i];
            batch.pos[i] = pos0 + off + i;
            batch.n_seq_id[i] = 1;
            batch.seq_id[i][0] = seq_id;
            batch.logits[i] = (logits_last && (off + i == n_total - 1)) ? 1 : 0;
        }
        batch.n_tokens = n;
        int rc = llama_decode(ctx, batch);
        llama_batch_free(batch);
        if (rc != 0) return rc;
    }
    return 0;
}

int main(int argc, char ** argv) {
    if (argc < 3) {
        fprintf(stderr, "Usage: %s <model.gguf> <n_threads> [n_ctx] [n_seq_max]\n", argv[0]);
        return 1;
    }
    const char * model_path = argv[1];
    int n_threads = atoi(argv[2]);
    int n_ctx = argc >= 4 ? atoi(argv[3]) : 4096;
    int n_seq_max = argc >= 5 ? atoi(argv[4]) : 16;

    llama_log_set([](enum ggml_log_level, const char *, void *) {}, nullptr);
    llama_backend_init();

    llama_model_params mparams = llama_model_default_params();
    mparams.n_gpu_layers = 0;
    llama_model * model = llama_model_load_from_file(model_path, mparams);
    if (!model) {
        std::cout << json({{"ok", false}, {"error", "failed to load model"}}).dump() << "\n" << std::flush;
        return 1;
    }
    const llama_vocab * vocab = llama_model_get_vocab(model);
    int n_vocab = llama_vocab_n_tokens(vocab);

    llama_context_params cparams = llama_context_default_params();
    cparams.n_ctx = n_ctx;
    cparams.n_batch = 512;
    cparams.n_ubatch = 512;
    cparams.n_seq_max = n_seq_max;
    cparams.kv_unified = true;
    cparams.n_threads = n_threads;
    cparams.n_threads_batch = n_threads;

    llama_context * ctx = llama_init_from_model(model, cparams);
    if (!ctx) {
        std::cout << json({{"ok", false}, {"error", "failed to init context"}}).dump() << "\n" << std::flush;
        llama_model_free(model);
        return 1;
    }
    llama_memory_t mem = llama_get_memory(ctx);

    // Ready handshake
    std::cout << json({
        {"ok", true},
        {"ready", true},
        {"n_vocab", n_vocab},
        {"n_threads", n_threads},
        {"n_seq_max", n_seq_max},
        {"peak_rss_mib", peak_rss_mib()}
    }).dump() << "\n" << std::flush;

    std::string line;
    while (std::getline(std::cin, line)) {
        if (line.empty()) continue;
        try {
            json req = json::parse(line);
            std::string cmd = req.at("cmd").get<std::string>();

            if (cmd == "tokenize") {
                std::string text = req.at("text").get<std::string>();
                bool add_special = req.value("add_special", false);
                auto toks = tokenize_text(vocab, text, add_special);
                std::cout << json({{"ok", true}, {"tokens", toks}}).dump() << "\n" << std::flush;
            } else if (cmd == "pin_prefix") {
                int slot = req.at("slot").get<int>();
                std::vector<llama_token> toks;
                if (req.contains("tokens")) {
                    toks = req.at("tokens").get<std::vector<llama_token>>();
                } else {
                    toks = tokenize_text(vocab, req.at("text").get<std::string>(), req.value("add_special", true));
                }
                llama_memory_seq_rm(mem, slot, -1, -1);
                double t0 = now_ms();
                int rc = decode_seq(ctx, toks, 0, slot, false, cparams.n_batch);
                double ms = now_ms() - t0;
                if (rc != 0) {
                    std::cout << json({{"ok", false}, {"error", "pin_prefix decode failed: " + std::to_string(rc)}}).dump() << "\n" << std::flush;
                } else {
                    std::cout << json({{"ok", true}, {"slot", slot}, {"n_tokens", toks.size()}, {"ms", ms}}).dump() << "\n" << std::flush;
                }
            } else if (cmd == "score_suffix") {
                int prefix_slot = req.at("prefix_slot").get<int>();
                int prefix_len = req.at("prefix_len").get<int>();
                int work_slot = req.value("work_slot", n_seq_max - 1);
                std::vector<llama_token> toks;
                if (req.contains("tokens")) {
                    toks = req.at("tokens").get<std::vector<llama_token>>();
                } else {
                    toks = tokenize_text(vocab, req.at("text").get<std::string>(), false);
                }
                auto cand_ids = req.at("candidate_ids").get<std::vector<int>>();

                double t0 = now_ms();
                llama_memory_seq_rm(mem, work_slot, -1, -1);
                if (prefix_slot >= 0 && prefix_len > 0) {
                    llama_memory_seq_cp(mem, prefix_slot, work_slot, -1, -1);
                }
                int rc = decode_seq(ctx, toks, prefix_len, work_slot, true, cparams.n_batch);
                if (rc != 0) {
                    llama_memory_seq_rm(mem, work_slot, -1, -1);
                    std::cout << json({{"ok", false}, {"error", "score_suffix decode failed: " + std::to_string(rc)}}).dump() << "\n" << std::flush;
                    continue;
                }
                const float * logits = llama_get_logits_ith(ctx, -1);
                std::vector<float> out_logits;
                out_logits.reserve(cand_ids.size());
                for (int id : cand_ids) {
                    out_logits.push_back((id >= 0 && id < n_vocab) ? logits[id] : -1e9f);
                }
                llama_memory_seq_rm(mem, work_slot, -1, -1);
                double ms = now_ms() - t0;
                std::cout << json({{"ok", true}, {"logits", out_logits}, {"n_tokens", toks.size()}, {"ms", ms}}).dump() << "\n" << std::flush;
            } else if (cmd == "score_batch_from_prefix") {
                // Decode a short shared prefix into tmp_slot (e.g., slot 2), then branch
                // up to (n_seq_max - 3) suffixes in parallel batches via seq_cp + single llama_decode.
                int tmp_slot = req.value("tmp_slot", 2);
                int base_work = tmp_slot + 1;
                int max_par = std::max(1, n_seq_max - base_work);

                std::vector<llama_token> ptoks;
                if (req.contains("prefix_tokens")) {
                    ptoks = req.at("prefix_tokens").get<std::vector<llama_token>>();
                } else {
                    ptoks = tokenize_text(vocab, req.at("prefix_text").get<std::string>(), req.value("add_special", true));
                }
                std::vector<std::vector<llama_token>> suffixes;
                if (req.contains("suffix_tokens")) {
                    suffixes = req.at("suffix_tokens").get<std::vector<std::vector<llama_token>>>();
                } else {
                    for (const auto & s : req.at("suffix_texts")) {
                        suffixes.push_back(tokenize_text(vocab, s.get<std::string>(), false));
                    }
                }
                auto cand_lists = req.at("candidate_ids_list").get<std::vector<std::vector<int>>>();

                double t0 = now_ms();
                llama_memory_seq_rm(mem, tmp_slot, -1, -1);
                int rc = decode_seq(ctx, ptoks, 0, tmp_slot, false, cparams.n_batch);
                double t1 = now_ms();
                if (rc != 0) {
                    llama_memory_seq_rm(mem, tmp_slot, -1, -1);
                    std::cout << json({{"ok", false}, {"error", "batch prefix decode failed: " + std::to_string(rc)}}).dump() << "\n" << std::flush;
                    continue;
                }

                int total_q = (int)suffixes.size();
                std::vector<std::vector<float>> all_logits(total_q);
                bool ok = true;
                int err_rc = 0;

                // Process in chunks fitting both max_par sequences and cparams.n_batch tokens
                int q_idx = 0;
                while (q_idx < total_q && ok) {
                    int chunk_q = 0;
                    int chunk_toks = 0;
                    while (q_idx + chunk_q < total_q && chunk_q < max_par) {
                        int sz = (int)suffixes[q_idx + chunk_q].size();
                        if (chunk_q > 0 && chunk_toks + sz > (int)cparams.n_batch) break;
                        chunk_toks += sz;
                        chunk_q++;
                    }

                    // Copy shared prefix to chunk_q work slots
                    for (int k = 0; k < chunk_q; ++k) {
                        llama_seq_id sid = base_work + k;
                        llama_memory_seq_rm(mem, sid, -1, -1);
                        llama_memory_seq_cp(mem, tmp_slot, sid, -1, -1);
                    }

                    llama_batch batch = llama_batch_init(chunk_toks, 0, 1);
                    std::vector<int> out_pos(chunk_q, -1);
                    int b_idx = 0;
                    for (int k = 0; k < chunk_q; ++k) {
                        const auto & st = suffixes[q_idx + k];
                        llama_seq_id sid = base_work + k;
                        for (size_t j = 0; j < st.size(); ++j) {
                            batch.token[b_idx] = st[j];
                            batch.pos[b_idx] = (int)ptoks.size() + (int)j;
                            batch.n_seq_id[b_idx] = 1;
                            batch.seq_id[b_idx][0] = sid;
                            bool is_last = (j + 1 == st.size());
                            batch.logits[b_idx] = is_last ? 1 : 0;
                            if (is_last) out_pos[k] = b_idx;
                            b_idx++;
                        }
                    }
                    batch.n_tokens = b_idx;
                    int brc = llama_decode(ctx, batch);
                    llama_batch_free(batch);
                    if (brc != 0) {
                        ok = false;
                        err_rc = brc;
                    } else {
                        for (int k = 0; k < chunk_q; ++k) {
                            const float * logits = llama_get_logits_ith(ctx, out_pos[k]);
                            const auto & cids = cand_lists[q_idx + k];
                            auto & dst = all_logits[q_idx + k];
                            dst.reserve(cids.size());
                            for (int id : cids) {
                                dst.push_back((id >= 0 && id < n_vocab) ? logits[id] : -1e9f);
                            }
                        }
                    }
                    for (int k = 0; k < chunk_q; ++k) {
                        llama_memory_seq_rm(mem, base_work + k, -1, -1);
                    }
                    q_idx += chunk_q;
                }

                llama_memory_seq_rm(mem, tmp_slot, -1, -1);
                double t2 = now_ms();
                if (!ok) {
                    std::cout << json({{"ok", false}, {"error", "batch suffix decode failed: " + std::to_string(err_rc)}}).dump() << "\n" << std::flush;
                } else {
                    std::cout << json({
                        {"ok", true},
                        {"logits_list", all_logits},
                        {"prefix_ms", t1 - t0},
                        {"batch_ms", t2 - t1},
                        {"total_ms", t2 - t0}
                    }).dump() << "\n" << std::flush;
                }
            } else if (cmd == "score_single_pass_multi") {
                // Physics check for Sitting 3 trained single-pass Step-2 readout:
                // decode one prompt once (optionally branching off prefix_slot) and read logits at multiple positions.
                int work_slot = req.value("work_slot", n_seq_max - 1);
                int prefix_slot = req.value("prefix_slot", -1);
                int prefix_len = req.value("prefix_len", 0);
                std::vector<llama_token> toks;
                if (req.contains("tokens")) {
                    toks = req.at("tokens").get<std::vector<llama_token>>();
                } else {
                    toks = tokenize_text(vocab, req.at("text").get<std::string>(), req.value("add_special", prefix_slot < 0));
                }
                auto readout_positions = req.at("readout_positions").get<std::vector<int>>();
                auto cand_ids = req.at("candidate_ids").get<std::vector<int>>();

                double t0 = now_ms();
                llama_memory_seq_rm(mem, work_slot, -1, -1);
                if (prefix_slot >= 0 && prefix_len > 0) {
                    llama_memory_seq_cp(mem, prefix_slot, work_slot, -1, -1);
                }
                int n = (int)toks.size();
                llama_batch batch = llama_batch_init(n, 0, 1);
                for (int i = 0; i < n; ++i) {
                    batch.token[i] = toks[i];
                    batch.pos[i] = prefix_len + i;
                    batch.n_seq_id[i] = 1;
                    batch.seq_id[i][0] = work_slot;
                    batch.logits[i] = 0;
                }
                for (int p : readout_positions) {
                    if (p >= 0 && p < n) batch.logits[p] = 1;
                }
                batch.n_tokens = n;
                int rc = llama_decode(ctx, batch);
                llama_batch_free(batch);
                std::vector<std::vector<float>> out;
                if (rc == 0) {
                    for (int p : readout_positions) {
                        const float * logits = llama_get_logits_ith(ctx, p);
                        std::vector<float> row;
                        for (int id : cand_ids) row.push_back((id >= 0 && id < n_vocab) ? logits[id] : -1e9f);
                        out.push_back(std::move(row));
                    }
                }
                llama_memory_seq_rm(mem, work_slot, -1, -1);
                double ms = now_ms() - t0;
                if (rc != 0) {
                    std::cout << json({{"ok", false}, {"error", "multi decode failed: " + std::to_string(rc)}}).dump() << "\n" << std::flush;
                } else {
                    std::cout << json({{"ok", true}, {"logits_list", out}, {"n_tokens", n}, {"ms", ms}}).dump() << "\n" << std::flush;
                }
            } else if (cmd == "rss") {
                std::cout << json({{"ok", true}, {"peak_rss_mib", peak_rss_mib()}}).dump() << "\n" << std::flush;
            } else if (cmd == "quit") {
                std::cout << json({{"ok", true}}).dump() << "\n" << std::flush;
                break;
            } else {
                std::cout << json({{"ok", false}, {"error", "unknown cmd: " + cmd}}).dump() << "\n" << std::flush;
            }
        } catch (const std::exception & e) {
            std::cout << json({{"ok", false}, {"error", e.what()}}).dump() << "\n" << std::flush;
        }
    }

    llama_free(ctx);
    llama_model_free(model);
    llama_backend_free();
    return 0;
}
