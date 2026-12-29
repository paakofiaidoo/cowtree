# Tests

## cowtree, all suites
The command line, the chat, the page and the runner. Needs a build first: ./install.sh

    for t in smoke mcp chat web board switch pulls watch tests wake term phone; do ./test/$t.sh || exit 1; done

- Parts: smoke, mcp, chat, web, board, switch, pulls, watch, tests, wake, term, phone
- One part: ./test/{part}.sh

## Rust code
Unit tests and lint.

    cargo test --release && cargo clippy --release --locked -- -D warnings
