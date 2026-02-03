//
// alpha-input: a minimal Rime filter plugin example.
//

#ifndef ALPHA_INPUT_FILTER_H_
#define ALPHA_INPUT_FILTER_H_

#include <deque>
#include <rime/common.h>
#include <rime/engine.h>
#include <rime/filter.h>

namespace alpha_input {

using namespace rime;

class AlphaInputFilter : public Filter {
 public:
  explicit AlphaInputFilter(const Ticket& ticket);
  ~AlphaInputFilter() override;

  an<Translation> Apply(an<Translation> translation, CandidateList* candidates) override;

  // 获取提交历史上下文
  const std::deque<string>& commit_history() const { return commit_history_; }
  string GetContextText() const;

 private:
  void OnCommit(const string& commit_text);
  void LoadConfig();

  std::deque<string> commit_history_;
  size_t context_window_size_ = 100;  // 默认窗口大小
  connection commit_connection_;
};

}  // namespace alpha_input

#endif  // ALPHA_INPUT_FILTER_H_


