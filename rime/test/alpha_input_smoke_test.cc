// encoding: utf-8
//
// Minimal smoke test for alpha_input filter plugin, without gtest dependency.
//

#include <iostream>

#include <rime/candidate.h>
#include <rime/filter.h>
#include <rime/setup.h>
#include <rime/ticket.h>
#include <rime/translation.h>

using namespace rime;

static bool check(bool cond, const char* msg) {
  if (!cond) {
    std::cerr << "[FAIL] " << msg << "\n";
  }
  return cond;
}

int main() {
  SetupLogging("alpha_input.smoke_test");

  static RIME_MODULE_LIST(test_modules, "alpha_input");
  LoadModules(test_modules);

  auto component = Filter::Require("alpha_input");
  if (!check(component != NULL, "Filter::Require(\"alpha_input\") returned NULL"))
    return 1;

  Ticket ticket;
  the<Filter> filter(component->Create(ticket));
  if (!check(bool(filter), "failed to create filter instance"))
    return 1;

  auto base_cand = New<SimpleCandidate>("base", 0, 3, "orig", "base");
  an<Translation> base_translation = New<UniqueTranslation>(base_cand);

  CandidateList prepared;
  auto filtered = filter->Apply(base_translation, &prepared);
  if (!check(bool(filtered), "filter->Apply returned null translation"))
    return 1;
  if (!check(!filtered->exhausted(), "filtered translation is exhausted"))
    return 1;

  auto c0 = filtered->Peek();
  if (!check(bool(c0), "first candidate is null"))
    return 1;
  if (!check(c0->text() == "test", "first candidate text is not 'test'"))
    return 1;
  if (!check(c0->type() == "alpha_input", "first candidate type is not 'alpha_input'"))
    return 1;

  filtered->Next();
  auto c1 = filtered->Peek();
  if (!check(bool(c1), "second candidate is null"))
    return 1;
  if (!check(c1->text() == "orig", "second candidate text is not 'orig'"))
    return 1;

  std::cerr << "[OK] alpha_input filter inserted 'test' candidate.\n";
  return 0;
}


