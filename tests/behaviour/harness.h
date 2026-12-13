// The behaviour tests' C++ runtime (tests/behaviour.rs): the script, the log, the conditions and fake timers. The same
// as harness.ts, so that both print the same lines for the same machine and script.
#pragma once

#include <algorithm>
#include <cstdint>
#include <cstdlib>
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

/// The lines one command may print: past them, the machine is stuck in a run-to-completion step that never ends.
constexpr std::size_t STEP_LIMIT = 20000;

/// A line of a script: `op arg value`, as written (`text`).
struct Command {
    std::string op;
    std::string arg;
    std::string value;
    std::string text;
};

/// A script's commands: one per line, without empty lines and `#` comments, read from a file, or from the standard
/// input (`-`) as they come, so that a script can be written as it runs (tests/behaviour.rs, random scripts).
struct Script {
    std::ifstream file;
    std::istream* in;

    explicit Script(const char* path) : in(&std::cin) {
        if (std::string(path) != "-") {
            file.open(path);
            in = &file;
        }
    }

    bool next(Command& c) {
        std::string line;
        while (std::getline(*in, line)) {
            if (!line.empty() && line.back() == '\r') line.pop_back();
            if (line.empty() || line[0] == '#') continue;
            std::istringstream words(line);
            c = Command{};
            words >> c.op >> c.arg >> c.value;
            c.text = line;
            return true;
        }
        return false;
    }
};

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

    /// The delays left of the pending timers, in the order they fire: ` 1000 300000`.
    std::string delays() const {
        std::vector<Pending> list = pending;
        std::sort(list.begin(), list.end(),
                  [](const Pending& a, const Pending& b) { return a.due < b.due || (a.due == b.due && a.id < b.id); });
        std::string text;
        for (const Pending& p : list) text += " " + std::to_string(p.due - now);
        return text;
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
    /// The events an action sends to the machine when it is called (`sends <action> <event>`), and the actions whose
    /// calls print the active states (`watch <action>`): an action is named as the script names it, a submachine's
    /// by the submachine states leading to it (`Job.begin`).
    std::map<std::string, std::vector<std::string>> sends;
    std::vector<std::string> watched;
    /// Sends an event to the machine; the machine's active states, as the line printed after each command.
    std::function<void(const std::string&)> send;
    std::function<std::string()> active;
#ifdef FSM_HARNESS_TIMERS
    FakeTimers timers;
#endif

    /// Lines printed since the last command (`> ...`).
    std::size_t printed = 0;

    /// Prints a line. Past STEP_LIMIT lines for one command, the machine is stuck in a step: `stuck`, and the run ends.
    void log(const std::string& line) {
        printed = line.rfind("> ", 0) == 0 ? 0 : printed + 1;
        std::cout << line << '\n';
        if (printed > STEP_LIMIT) {
            std::cout << "stuck" << std::endl;
            std::exit(0);
        }
    }

    /// A condition is false until a script sets it; each evaluation is printed.
    bool condition(const std::string& prefix, const std::string& name) {
        auto it = conditions.find(name);
        const bool value = it != conditions.end() && it->second;
        log("check " + prefix + " " + name + (value ? " true" : " false"));
        return value;
    }

    /// The action `action` of the machine `prefix` (`Outer.Job`) was called.
    void called(const std::string& prefix, const std::string& action) {
        const std::size_t dot = prefix.find('.');
        const std::string name = (dot == std::string::npos ? "" : prefix.substr(dot + 1) + ".") + action;
        if (std::find(watched.begin(), watched.end(), name) != watched.end()) log("watch " + name + " " + active());
        auto it = sends.find(name);
        if (it == sends.end()) return;
        for (const std::string& event : it->second) send(event);
    }
};

}  // namespace harness
