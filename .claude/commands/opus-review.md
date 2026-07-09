# /opus-review

Generate a review packet for the current session's changes and run the review.

## Steps

1. Get the diff for this session:
   ```
   git diff HEAD~1..HEAD --stat
   git diff HEAD~1..HEAD
   ```
   (Or `git diff` for uncommitted changes)

2. Fill in `docs/reviews/latest-review.md` using `docs/reviews/OPUS_REVIEW_TEMPLATE.md`

3. Check reviewer availability:
   - If an Opus model is available as a subagent: invoke `opus-overseer` with the
     diff and the filled template
   - If Opus is NOT available: perform an adversarial self-review as follows:
     * Label the review clearly: "claude-sonnet-4-6 (adversarial self-review, NOT Opus)"
     * Actively try to find problems, not confirm that things are fine
     * Ask: "What assumption am I making here that could be wrong?"
     * Ask: "What edge case did I not test?"
     * Ask: "What would break if this ran on macOS or Linux today?"
     * Ask: "Does any unsafe block have a valid SAFETY comment?"
     * Ask: "Did I claim runtime verification I cannot actually provide?"

4. Address any CRITICAL findings before committing

5. Record MEDIUM and LOW findings in `docs/LOOP_LOG.md` for the next session

## Model routing note

This project's review policy uses Opus for architecture/FFI/cross-platform/privacy
reviews and Sonnet for implementation/refactors/test writing/docs. If you are
running as Sonnet and Opus routing is unavailable, the self-review is the fallback
— but mark it clearly. Do not claim an Opus review occurred if it did not.
