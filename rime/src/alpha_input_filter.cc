// encoding: utf-8
//
// alpha-input: a minimal Rime filter plugin example.
//

#include <rime/candidate.h>
#include <rime/config.h>
#include <rime/engine.h>
#include <rime/schema.h>
#include <rime/translation.h>

#include "alpha_input_filter.h"

namespace alpha_input {

namespace {

class AlphaInputTestTranslation : public PrefetchTranslation {
 public:
  explicit AlphaInputTestTranslation(an<Translation> translation)
      : PrefetchTranslation(translation) {}

 protected:
  bool Replenish() override {
    if (inserted_) {
      return false;
    }
    inserted_ = true;

    size_t start = 0;
    size_t end = 0;
    if (translation_ && !translation_->exhausted()) {
      if (auto cand = translation_->Peek()) {
        start = cand->start();
        end = cand->end();
      }
    }

    cache_.push_back(
        New<SimpleCandidate>("alpha_input", start, end, "test", "alpha-input"));
    return true;
  }

 private:
  bool inserted_ = false;
};

}  // namespace

AlphaInputFilter::AlphaInputFilter(const Ticket& ticket) : Filter(ticket) {
  LoadConfig();
  if (engine_) {
    // 连接 Engine 的 CommitSink 信号来监听提交事件
    commit_connection_ = engine_->sink().connect(
        [this](const string& commit_text) { OnCommit(commit_text); });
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

  // 从配置读取窗口大小，默认 100
  string name_space_key = name_space_.empty() ? "alpha_input" : name_space_;
  int window_size = 100;
  if (config->GetInt(name_space_key + "/context_window_size", &window_size)) {
    if (window_size > 0) {
      context_window_size_ = static_cast<size_t>(window_size);
    }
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

an<Translation> AlphaInputFilter::Apply(an<Translation> translation,
                                       CandidateList* /*candidates*/) {
  return New<AlphaInputTestTranslation>(translation);
}

}  // namespace alpha_input


