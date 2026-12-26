# Tests

## Phone apps
User and shop app on a phone.

    ./scripts/phone-test.sh

- Parts: sign-in, booking, car care
- One part: ./scripts/phone-test.sh --only {part}
- Failed only: ./scripts/phone-test.sh --again {failed}
- Changed only: ./scripts/phone-test.sh --changed
- Needs: android phone
- Report: reports/phone

## Website, all pages
Opens every page and form.

    npx playwright test

- Report: test-results

## Lines

Tests on one line wait for each other. Lines run side by side. A test with `Needs: android phone` is on the line Phone, a
test with `Needs: iphone` on the line iPhone, and every other test on the line This computer. A test that keeps something
else busy names its own line, for example a script that only starts a job in the cloud:

    - Line: AWS

## A run that something else drives

A phone script or a job on another machine shows on the Tests page too. It tells it:

    id=$(cowtree chat test outside start <project> "<name>")
    cowtree chat test outside step $id <passed> <failed> <of>
    cowtree chat test outside end $id passed|failed [<log file>]

## Short answers

`cowtree chat test report <run>` gives the counts, what is new or fixed since the last run, and each failed test with its
file, line and first error. The log stays in a file; `report <run> full` shows its end.

`cowtree chat test run <project> "<test>" failed` runs only the parts that failed, or the "Failed only" command with
`{failed}` set to the places of the failed tests. `run ... changed` runs the "Changed only" command; the script itself
finds what the branch touches.

