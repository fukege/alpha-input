// encoding: utf-8
//
// alpha-input: a minimal Rime filter plugin example.
//

#include <algorithm>
#include <vector>

// Include CXX bridge headers
// These paths are set by CMake
#include "cxx.h"
#include "cxx_bridge.rs.h"

#include <rime/candidate.h>
#include <rime/config.h>
#include <rime/engine.h>
#include <rime/schema.h>
#include <rime/translation.h>

#include "alpha_input_filter.h"

namespace alpha_input {

namespace {

// 用于存储候选词和相似度的结构
struct CandidateWithSimilarity {
  an<Candidate> candidate;
  float similarity;
  size_t original_index;
};

// 使用相似度排序候选词的 Translation
class SimilaritySortedTranslation : public PrefetchTranslation {
 public:
  SimilaritySortedTranslation(an<Translation> translation,
                              const rime::string& context,
                              const ::PredictiveSimilarity* predictive_similarity,
                              size_t candidate_count)
      : PrefetchTranslation(translation),
        context_(context),
        predictive_similarity_(predictive_similarity),
        candidate_count_(candidate_count),
        sorted_(false) {}

 protected:
  bool Replenish() override {
    if (sorted_) {
      return false;
    }
    sorted_ = true;

    // 收集候选词（从 translation_ 收集，PrefetchTranslation 已经保存了它）
    std::vector<CandidateWithSimilarity> candidates_with_sim;
    size_t index = 0;
    size_t collected = 0;

    // 临时保存当前 translation 的状态
    // 注意：我们需要创建一个新的迭代，因为 PrefetchTranslation 的 translation_ 可能已经被消耗
    // 但 PrefetchTranslation 的构造函数会保存原始 translation，所以我们可以直接使用
    while (!translation_->exhausted() && collected < candidate_count_) {
      if (auto cand = translation_->Peek()) {
        candidates_with_sim.push_back({cand, 0.0f, index});
        collected++;
        index++;
      }
      translation_->Next();
    }

    if (candidates_with_sim.empty() || !predictive_similarity_) {
      // 如果没有候选词或没有排序器，直接使用原始顺序
      // 将已收集的候选词加入缓存
      for (const auto& item : candidates_with_sim) {
        cache_.push_back(item.candidate);
      }
      // 添加剩余的候选词
      while (!translation_->exhausted()) {
        if (auto cand = translation_->Peek()) {
          cache_.push_back(cand);
        }
        translation_->Next();
      }
      return !cache_.empty();
    }

    // 准备输入：上下文作为输入
    // 注意：这里使用上下文作为输入，因为相似度计算需要上下文来预测下一个词
    rime::string input = context_;

    // 转换为 Rust 字符串
    rust::Vec<rust::String> candidate_strings;
    for (const auto& item : candidates_with_sim) {
      candidate_strings.push_back(rust::String(item.candidate->text()));
    }

    // 计算相似度
    try {
      rust::Slice<const rust::String> candidates_slice(
          candidate_strings.data(), candidate_strings.size());
      rust::Vec<::Similarity> similarities =
          predictive_similarity_->compute_similarities(
              rust::Str(input), candidates_slice);

      // 更新相似度
      for (size_t i = 0; i < similarities.size() && i < candidates_with_sim.size();
           ++i) {
        candidates_with_sim[i].similarity = similarities[i].similarity;
      }
    } catch (const rust::Error& e) {
      // 如果计算失败，使用原始顺序
      for (const auto& item : candidates_with_sim) {
        cache_.push_back(item.candidate);
      }
      return !cache_.empty();
    }

    // 按相似度降序排序
    std::sort(candidates_with_sim.begin(), candidates_with_sim.end(),
              [](const CandidateWithSimilarity& a,
                 const CandidateWithSimilarity& b) {
                return a.similarity > b.similarity;
              });

    // 添加到缓存
    for (const auto& item : candidates_with_sim) {
      cache_.push_back(item.candidate);
    }

    // 添加剩余的候选词（按原始顺序）
    while (!translation_->exhausted()) {
      if (auto cand = translation_->Peek()) {
        cache_.push_back(cand);
      }
      translation_->Next();
    }

    return !cache_.empty();
  }

 private:
  rime::string context_;
  const ::PredictiveSimilarity* predictive_similarity_;
  size_t candidate_count_;
  bool sorted_;
};

}  // namespace

AlphaInputFilter::AlphaInputFilter(const Ticket& ticket) : Filter(ticket) {
  LoadConfig();
  InitializePredictiveSimilarity();
  if (engine_) {
    // 连接 Engine 的 CommitSink 信号来监听提交事件
    commit_connection_ = engine_->sink().connect(
        [this](const rime::string& commit_text) { OnCommit(commit_text); });
  }
}

AlphaInputFilter::~AlphaInputFilter() {
  // 断开信号连接
  if (commit_connection_.connected()) {
    commit_connection_.disconnect();
  }
}

void AlphaInputFilter::LoadConfig() {
  if (!engine_ || !engine_->schema()) {
    return;
  }
  Config* config = engine_->schema()->config();
  if (!config) {
    return;
  }

  string name_space_key = name_space_.empty() ? "alpha_input" : name_space_;

  // 从配置读取窗口大小，默认 100
  int window_size = 100;
  if (config->GetInt(name_space_key + "/context_window_size", &window_size)) {
    if (window_size > 0) {
      context_window_size_ = static_cast<size_t>(window_size);
    }
  }

  // 从配置读取用于排序的候选词数量，默认 10
  int candidate_count = 10;
  if (config->GetInt(name_space_key + "/candidate_count_for_sorting",
                     &candidate_count)) {
    if (candidate_count > 0) {
      candidate_count_for_sorting_ = static_cast<size_t>(candidate_count);
    }
  }

  // 从配置读取模型路径
  config->GetString(name_space_key + "/model_path", &model_path_);
  config->GetString(name_space_key + "/tokenizer_path", &tokenizer_path_);
  config->GetString(name_space_key + "/lmdb_path", &lmdb_path_);

  // 检查是否启用相似度排序
  bool enabled = false;
  if (config->GetBool(name_space_key + "/similarity_enabled", &enabled)) {
    similarity_enabled_ = enabled;
  } else {
    // 如果配置了模型路径，默认启用
    similarity_enabled_ = !model_path_.empty();
  }
}

void AlphaInputFilter::OnCommit(const string& commit_text) {
  if (commit_text.empty()) {
    return;
  }

  // 追加到历史
  commit_history_.push_back(commit_text);

  // 如果超过窗口大小，删除最旧的内容
  while (commit_history_.size() > context_window_size_) {
    commit_history_.pop_front();
  }
}

string AlphaInputFilter::GetContextText() const {
  string result;
  for (const auto& text : commit_history_) {
    result += text;
  }
  return result;
}

bool AlphaInputFilter::InitializePredictiveSimilarity() {
  if (!similarity_enabled_ || model_path_.empty() || tokenizer_path_.empty() ||
      lmdb_path_.empty()) {
    return false;
  }

  try {
    rust::Str model_path = model_path_;
    rust::Str tokenizer_path = tokenizer_path_;
    rust::Str lmdb_path = lmdb_path_;

    rust::Box<::PredictiveSimilarity> ps = new_predictive_similarity(
        model_path, tokenizer_path, lmdb_path, 768,  // hidden_size
        0,                                            // optimization_level
        128,                                          // max_input_length
        "cpu"                                         // inference_hardware
    );

    predictive_similarity_ = std::move(ps);
    return true;
  } catch (const rust::Error& e) {
    // 初始化失败，但不影响其他功能
    return false;
  }
}

an<Translation> AlphaInputFilter::Apply(an<Translation> translation,
                                       CandidateList* /*candidates*/) {
  if (!similarity_enabled_ || !predictive_similarity_.has_value()) {
    // 如果未启用相似度排序，返回原始翻译
    return translation;
  }

  // 获取上下文文本
  rime::string context = GetContextText();

  // 使用相似度排序
  return New<SimilaritySortedTranslation>(
      translation, context, predictive_similarity_->operator->(),
      candidate_count_for_sorting_);
}

}  // namespace alpha_input


