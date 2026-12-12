#pragma once
#include <atomic>
#include <cstdint>

namespace mkwvk::psycho_fit {

// Lives with one retained image. The replay resets it only when the pool has no other owner.
class OrderedWrite {
    enum class State : uint8_t { Empty, Recorded, Submitted };
    std::atomic<State> state{State::Empty};
public:
    void reset() { state.store(State::Empty, std::memory_order_relaxed); }
    void recorded() { state.store(State::Recorded, std::memory_order_relaxed); }
    void finish(bool submitted) {
        const auto value = state.load(std::memory_order_relaxed);
        state.store(submitted && value == State::Recorded ? State::Submitted : State::Empty,
                    std::memory_order_release);
    }
    bool ready(bool crossed) const {
        const auto value = state.load(std::memory_order_acquire);
        return value == State::Submitted || (!crossed && value == State::Recorded);
    }
};

struct PartWrites {
    OrderedWrite* fit = nullptr;
    OrderedWrite* aa = nullptr;
    void finish(bool submitted) const {
        if (fit) fit->finish(submitted);
        if (aa) aa->finish(submitted);
    }
};

}  // namespace mkwvk::psycho_fit
