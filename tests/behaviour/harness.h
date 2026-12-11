// The behaviour tests' C++ runtime (tests/behaviour.rs): the script, the log, the conditions and fake timers. The same
// as harness.ts, so that both print the same lines for the same machine and script.
#pragma once

#include <algorithm>
#include <cstdint>
#include <fstream>
#include <functional>
#include <iostream>
#include <map>
#include <sstream>
#include <string>
#include <utility>
#include <vector>

#if __has_include("FsmTimers.h")
#include "FsmTimers.h"
#define FSM_HARNESS_TIMERS 1
#endif

namespace harness {

/// A line of a script: `op arg value`, as written (`text`).
struct Command {
    std::string op;
    std::string arg;
    std::string value;
    std::string text;
};

/// The script's commands: one per line, without empty lines and `#` comments.
inline std::vector<Command> readScript(const char* path) {
    std::ifstream in(path);
    std::vector<Command> script;
    std::string line;
    while (std::getline(in, line)) {
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line.empty() || line[0] == '#') continue;
        std::istringstream words(line);
        Command c;
        words >> c.op >> c.arg >> c.value;
        c.text = line;
        script.push_back(c);
    }
    return script;
}

#ifdef FSM_HARNESS_TIMERS
/// Timers on a fake clock that only advance() moves: the due timers fire in the order they are due, then started.
struct FakeTimers : FsmTimers {
    struct Pending {
        std::uint64_t due;
        Id id;
        std::function<void()> fire;
    };
    std::uint64_t now = 0;
    Id next = 1;
    std::vector<Pending> pending;

    Id startTimer(std::chrono::milliseconds delay, std::function<void()> fire) override {
        const Id id = next++;
        pending.push_back({now + static_cast<std::uint64_t>(delay.count()), id, std::move(fire)});
        return id;
    }

    void cancelTimer(Id id) override {
        pending.erase(std::remove_if(pending.begin(), pending.end(), [id](const Pending& p) { return p.id == id; }),
                      pending.end());
    }

    void advance(std::uint64_t ms) {
        const std::uint64_t until = now + ms;
        for (;;) {
            auto first = pending.end();
            for (auto p = pending.begin(); p != pending.end(); ++p) {
                if (p->due <= until && (first == pending.end() || p->due < first->due ||
                                        (p->due == first->due && p->id < first->id))) {
                    first = p;
                }
            }
            if (first == pending.end()) break;
            now = first->due;
            std::function<void()> fire = std::move(first->fire);
            pending.erase(first);
            fire();
        }
        now = until;
    }
};
#endif

struct Harness {
    std::map<std::string, bool> conditions;
#ifdef FSM_HARNESS_TIMERS
    FakeTimers timers;
#endif

    void log(const std::string& line) { std::cout << line << '\n'; }

    /// A condition is false until a script sets it.
    bool condition(const std::string& name) {
        auto it = conditions.find(name);
        return it != conditions.end() && it->second;
    }
};

}  // namespace harness
