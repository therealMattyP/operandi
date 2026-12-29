# Shot list: actions

Original Operandi design, like the rest of the shot list (SHOT-Q1..Q6 in
[SPECIFICATION_QUESTIONS.md](../SPECIFICATION_QUESTIONS.md)). Choices are
*provisional*.

- **SHOT-Q7 (open).** An actor a shot picks nothing for plays what it played
  before the first shot was entered. A pass group without a pick (SHOT-Q1)
  keeps what the last shot switched to instead.
- **SHOT-Q8 (open).** Leaving a shot puts the actions back, unlike the passes
  (SHOT-Q2), so looking through a shot never leaves another action to edit.
- **SHOT-Q9 (open).** Entering a shot doesn't use Auto Fit: the shot's frames
  are the range.
- **SHOT-Q10 (open).** A shot picks one action per actor. Several actions
  don't multiply its renders, as several passes do.
