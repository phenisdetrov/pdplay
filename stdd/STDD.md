# How we work: STDD (Specification and Test Driven Development)

Development cycle iteration: [Specification] > [Tests] > [Code]
- The specification declares the required behavior
- Tests are derived from the specification criteria
- Code is written to satisfy the specification first, and the tests only second
- Do not write tests or code until the user approves the criteria
- If the specification, a test, and the code disagree, stop and ask the user. Do not adjust one to match another on your own

## Specification
- Naming format: "domain"+"__"+"system_capability"+".md"
- Create a file per system capability, not per task
- A criterion describes observable behavior. It contains no technologies or implementation details
- The format to follow is shown in stdd/specification/.template.md

## Working with specification files
- Before a task, read the specification that covers it. Create a new file only for a new capability
- One behavior per row
- Test: path from the project root, then " - ", then how it tests. Write "--" if there is no test yet
- Behavior changes: update the criterion first, then the test, then the code
- Bug: add a test that catches it, then fix the code
- If the specification does not cover a case, ask the user. Do not decide silently
- Add, change, or delete criteria only with the user's approval

## Tests
- Naming format: "i__" (internal) or "e__" (external) + "condition_and_result". In Python, prefix with "test_"; in Go, end with "_test"
  - Internal tests call the code directly
  - External tests go only through the UI, API, or CLI
- Within the first 5 lines of the test, add a comment explaining what is given and what is expected
- Every test verifies a criterion and is listed in the table. If a test seems necessary but has no criterion, tell the user and explain your concerns
- A new test must fail first, and for the right reason
- Do not modify, delete, or skip external tests without the user's permission
- When a test is moved or renamed, immediately update its specification file to match

## Status
- "OK": all tests in the row passed; "KO": at least one failed; "--": there is no check or it has not been run
- Set the status only from an actual test run, never by assumption
- If a criterion or its test has changed, set the status to "--" until the next run
- Only the user sets the status of "manual" rows


## Project files
- project/
