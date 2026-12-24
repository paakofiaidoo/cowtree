# Tests

## Phone apps
User and shop app on a phone.

    ./scripts/phone-test.sh

- Parts: sign-in, booking, car care
- One part: ./scripts/phone-test.sh --only {part}
- Needs: android phone
- Report: reports/phone

## Website, all pages
Opens every page and form.

    npx playwright test

- Report: test-results
