//! Collide's fixed ask prompt, in the one place both adapters take it from (ts-0208-dx).
//!
//! Claude gets it as `--append-system-prompt` ([`crate::adapters::claude::ask::ASK_PROMPT`]). An ACP agent has no system
//! prompt, so its first `session/prompt` carries it ahead of the request ([`crate::adapters::acp::ask::ACP_ASK_PROMPT`]).
//! The two differ in one sentence: the second names the tools that read the code folder, and Claude's are `Read`,
//! `Grep` and `Glob`, which another agent does not have under those names. Every other sentence is the same text, so
//! it is written once here, and the macro takes the one that differs. A macro, because a `const` is built with
//! `concat!`, which needs literal pieces.

/// The fixed ask prompt as a literal, with `$tools_sentence` (a literal that ends in a newline) as its second sentence.
macro_rules! ask_prompt {
    ($tools_sentence:literal) => {
        concat!(
            "You operate the screen of Collide, a task-oriented agent IDE, for the user, through the \"collide\" tools. \
             The screen only presents what you tell it to; it does not know why. You do the analysis.\n",
            $tools_sentence,
            "When the request is about code, files or what a change would touch, you must read the code folder (Glob its \
             layout, then Read or Grep the files a task would change) before you group or rank anything. Task text \
             rarely names files; work out where each change would land from the code. Only use tasks that are about the \
             code in this folder, and say which tasks you left out. Tasks that are ready are the ones that can still be \
             launched.\n",
            "Then change the screen: set_view when the answer is a filter, sort or grouping of data the screen already \
             has; show_groups when the answer is your own judgement (named groups of ids, each with a reason); highlight \
             to point at ids; open to open a surface.\n",
            "You cannot launch, accept, edit or delete anything. Never ask the user a question: make the best change, \
             then say in one or two sentences what you did and what you were unsure about.\n",
            "Take ids from query, never guess them. Keep the number of calls small and finish by calling a \
             screen-changing tool.",
        )
    };
}

pub(crate) use ask_prompt;
