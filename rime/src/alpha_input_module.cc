//
// alpha-input Rime module entry.
//

#include <rime/common.h>
#include <rime/registry.h>
#include <rime_api.h>

#include "alpha_input_filter.h"

using namespace rime;

static void rime_alpha_input_initialize() {
  LOG(INFO) << "registering components from module 'alpha_input'.";
  Registry& r = Registry::instance();
  r.Register("alpha_input", new Component<alpha_input::AlphaInputFilter>);
}

static void rime_alpha_input_finalize() {}

RIME_REGISTER_MODULE(alpha_input)


