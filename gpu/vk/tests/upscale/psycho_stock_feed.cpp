#include <cassert>
#include <cstdint>
namespace ur { constexpr int DLSS = 1; }
namespace psycho_fit {
struct Binding { int buffer = 0; uint64_t generation = 0; };
struct OrderedWrite {};
}
psycho_fit::OrderedWrite submit;
bool matched_lease = true;
psycho_fit::Binding draw_ordered_wide_coverage(int view, const psycho_fit::OrderedWrite*& state, bool& crossed) {
    crossed = true;
    if (!matched_lease || !view) return {};
    state = &submit;
    return {17, 329};
}
struct State {
    bool available = true, certified_prep = true, stock_prep = true;
    unsigned outputs = 0, certified = 0, stock = 0;
};
struct Options { int hdr = 2, dlss5 = 0; } opts;
bool quality = true;
bool dlss_feature_quality() { return quality; }
Options settings_now() { return opts; }
bool make_wide_output(State& s) { ++s.outputs; return s.available; }
bool make_wide_prep(State& s, bool cert) {
    if (cert) { ++s.certified; return s.certified_prep; }
    ++s.stock;
    return s.stock_prep;
}
struct Feed { bool fixed_basis, read_coverage; };
Feed choose(State& s, bool psycho_requested, int wide_input, int mode = ur::DLSS, bool alternate = false,
            bool pre = false, bool rgba = true, bool hdr = true, bool packed_color = false, bool show_motion = false) {

#include "cut/psycho_stock_feed_choice.inc"

    return {fixed_basis, ordered_prep};
}
int main() {
    State s;
    const auto wide = choose(s, true, 13);
    const auto missing = choose(s, true, 0);
    matched_lease = false;
    const auto stale = choose(s, true, 13);
    matched_lease = true;
    const auto recovered = choose(s, true, 13);
    assert(wide.fixed_basis && wide.read_coverage && missing.fixed_basis && !missing.read_coverage);
    assert(stale.fixed_basis && !stale.read_coverage && recovered.fixed_basis && recovered.read_coverage);
    assert(s.outputs == 4 && s.certified == 2 && s.stock == 4);
    assert(!choose(s, false, 13).fixed_basis);
    assert(!choose(s, true, 13, 2).fixed_basis);
    assert(!choose(s, true, 13, ur::DLSS, true).fixed_basis);
    assert(!choose(s, true, 13, ur::DLSS, false, true).fixed_basis);
    assert(!choose(s, true, 13, ur::DLSS, false, false, false).fixed_basis);
    assert(!choose(s, true, 13, ur::DLSS, false, false, true, false).fixed_basis);
    assert(!choose(s, true, 13, ur::DLSS, false, false, true, true, true).fixed_basis);
    assert(!choose(s, true, 13, ur::DLSS, false, false, true, true, false, true).fixed_basis);
    quality = false;
    assert(!choose(s, true, 13).fixed_basis);
    quality = true;
    opts.hdr = 1;
    assert(!choose(s, true, 13).fixed_basis);
    opts.hdr = 2;
    opts.dlss5 = 1;
    assert(!choose(s, true, 13).fixed_basis);
    opts.dlss5 = 0;
    assert(s.outputs == 4 && s.certified == 2 && s.stock == 4);
    s.certified_prep = false;
    auto no_certificate_pipeline = choose(s, true, 13);
    assert(no_certificate_pipeline.fixed_basis && !no_certificate_pipeline.read_coverage);
    s.stock_prep = false;
    assert(!choose(s, true, 0).fixed_basis);
    s.available = false;
    assert(!choose(s, true, 13).fixed_basis);
}
