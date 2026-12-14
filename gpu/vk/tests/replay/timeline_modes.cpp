// The timeline's values (vk_replay.cpp: do_submit, do_present's value, the ordered and queued paths, cut): each
// submission and present signals a new value in order across normal replay, frame dumps (legacy) and the queue; a present
// with a reserved value takes no second one; the synchronous branches keep their order lock.
#include "check.h"
#include "source_text.h"
#include "std_all.h"
#include <deque>
std::atomic<uint64_t> pushed{0}, q_values{0};
uint64_t present_value = 0, last = 0;
unsigned allocations = 0;
void signal(uint64_t v) {
  REQUIRE(v > last);
  last = v, pushed = v, allocations++;
}
struct TurfActorSnapshot {};
bool run_submit(const uint64_t*, int, uint64_t value, uint64_t, bool, TurfActorSnapshot) { return signal(value), true; }
void submit_job(std::vector<uint64_t>&, uint64_t value, uint64_t, const TurfActorSnapshot&) { signal(value); }
#include "cut/tm_do_submit.inc"
void direct_present() {
#include "cut/tm_direct_present.inc"
  signal(value);
}
void ordered_submit() {
  std::vector<uint64_t> h;
  uint64_t queue = 0;
  TurfActorSnapshot turf_actor;
#include "cut/tm_ordered_submit.inc"
}
void ordered_present() {
#include "cut/tm_ordered_present.inc"
  const auto reserved = q_values.load();
  direct_present();
  REQUIRE(q_values.load() == reserved);
}
enum Kind { JOB_SUBMIT, JOB_PRESENT };
struct Job { Kind kind; uint64_t value = 0; };
void queued(Kind kind) {
  Job j{kind};
#include "cut/tm_enqueue.inc"
  if (kind == JOB_PRESENT) {
    present_value = j.value;
    const auto reserved = q_values.load();
    direct_present();
    REQUIRE(q_values.load() == reserved);
  } else {
    signal(j.value);
  }
}

TEST_CASE("timeline values across ordered, dump/legacy and queued paths") {
  for (unsigned frame = 0; frame < 100; frame++) {   // (normal replay, a frame dump's legacy replay, normal again)
    ordered_submit(), ordered_present(), do_submit(nullptr, 0, {}), direct_present(), ordered_submit(), ordered_present();
  }
  CHECK((last == 600 && q_values == 600 && allocations == 600));
  for (unsigned i = 0; i < 100; i++) do_submit(nullptr, 0, {}), direct_present(), queued(JOB_SUBMIT), queued(JOB_PRESENT);
  CHECK((last == 1000 && q_values == 1000 && allocations == 1000));
  q_values = 1100;   // (ordered work allocated ahead of the last submission)
  do_submit(nullptr, 0, {});
  CHECK((last == 1101 && q_values == 1101));
  const std::string s = read_repo_file("gpu/vk/vk_replay.cpp");
  for (const char* f : {"void submit_q(", "void present_tagged("}) {
    const std::string body = src_block(s, f), branch = body.substr(src_at(body, "    if (!async_on()) {"));
    CHECK_MESSAGE(src_at(branch, "sync_order_mu") < src_at(branch, "if (sync_waits_on())"), f);
  }
}

namespace queue_order {
#include "cut/tm_queues.inc"
struct Queues : std::unordered_map<uint64_t, QueueRun> {
  unsigned scans = 0;
  auto begin() { ++scans; return std::unordered_map<uint64_t, QueueRun>::begin(); }
} qruns;
std::mutex replay_mu;
std::atomic<uint64_t> ev_cpu_signals{7}, ev_cpu_settled{6};
uint64_t ev_looked, finished, settled_at_finish;
bool ev_looked_any, rec_cur = true, signal_during_wait = true;
int64_t st_forced[4];
double st_stopped_max_ms;
auto blocked_since = std::chrono::steady_clock::now();
unsigned updates, wait_probes;
uint8_t* wake_after_resume;
std::vector<std::pair<uint64_t, bool>> resumed;
bool dump_on() { return false; }
void rb_span_close() {}
void finish_recording(uint64_t value) {
  finished = value;
  settled_at_finish = ev_cpu_settled.load();
  rec_cur = false;
}
bool wait_met_at(const uint8_t* p) {
  ++wait_probes;
  if (signal_during_wait) ++ev_cpu_signals, signal_during_wait = false;
  return *p != 0;
}
void resume_queue(uint64_t queue, bool forced) {
  resumed.emplace_back(queue, forced);
  if (wake_after_resume) *wake_after_resume = 1;
  qruns.at(queue).waiting = false;
  qruns.at(queue).later.clear();
}
void update_blocked() { ++updates; }
#include "cut/tm_drain.inc"

TEST_CASE("a drain runs ready queues first and forces the oldest wait with one initial scan") {
  const uint8_t waiting = 0, ready = 1;
  qruns[1].waiting = true;
  qruns[1].value = 8;
  qruns[1].p = &waiting;
  qruns[1].later.push_back({{}, 19, {}});
  burst_begin(2);
  schedule();
  CHECK(ev_cpu_signals.load() == 8);
  CHECK(ev_cpu_settled.load() == 6);
  burst_end();
  CHECK(finished == 19);
  CHECK(settled_at_finish == 6);
  CHECK(ev_cpu_settled.load() == 7);   // a signal during the look still needs another look
  qruns[2].waiting = qruns[3].waiting = true;
  qruns[2].value = 4;
  qruns[2].p = &waiting;
  qruns[3].value = 12;
  qruns[3].p = &ready;
  CHECK(oldest_unfinished() == 4);
  qruns.scans = wait_probes = 0;
  rec_cur = true;
  drain(3);
  CHECK((resumed == std::vector<std::pair<uint64_t, bool>>{{3, false}, {2, true}, {1, true}}));
  std::printf("three-queue drain visited the queue map %u times and tested %u waits\n", qruns.scans, wait_probes);
  // One burst scan and four schedule passes, including the empty final one.
  CHECK(qruns.scans == 5);
  CHECK(wait_probes == 6);
  CHECK(finished == 19);
  CHECK(settled_at_finish == 7);
  CHECK(ev_cpu_settled.load() == 8);
  CHECK(oldest_unfinished() == UINT64_MAX);
  drain(3);
  CHECK(st_forced[3] == 1);
  CHECK(updates == 1);
  CHECK_FALSE(burst_open);

  // The earlier wait becomes ready when a later queue runs. Any forced
  // candidate seen before progress must be discarded and its wait retested.
  qruns.clear();
  resumed.clear();
  qruns[0].waiting = qruns[UINT64_MAX].waiting = true;
  auto it = qruns.begin();
  const uint64_t early = it->first;
  uint8_t delayed = 0;
  it->second.p = &delayed;
  it->second.value = 25;
  ++it;
  const uint64_t late = it->first;
  it->second.p = &ready;
  it->second.value = 26;
  wake_after_resume = &delayed;
  wait_probes = 0;
  drain(3);
  wake_after_resume = nullptr;
  CHECK((resumed == std::vector<std::pair<uint64_t, bool>>{{late, false}, {early, false}}));
  CHECK(wait_probes == 3);

  // A queued-only successor goes first without forcing. Equal oldest waits
  // follow map iteration order. UINT64_MAX is a valid queue ID, but a value
  // of UINT64_MAX is the sentinel for no selection.
  resumed.clear();
  qruns[7].later.push_back({{}, 31, {}});
  for (uint64_t id : {uint64_t{0}, uint64_t{UINT64_MAX}, uint64_t{42}}) {
    auto& q = qruns[id];
    q.waiting = true;
    q.value = id == 42 ? UINT64_MAX : 32;
    q.p = &waiting;
  }
  std::vector<std::pair<uint64_t, bool>> expected{{7, false}};
  for (const auto& [id, q] : qruns)
    if (q.waiting && q.value == 32) expected.emplace_back(id, true);
  drain(3);
  CHECK(resumed == expected);
  CHECK(qruns.at(42).waiting);
  qruns.clear();
}
}  // namespace queue_order
