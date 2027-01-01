<!-- help-ids: ; template: concept ; since: 0.1.2 -->
# Formulas

An **Expression** node in the [Schematic](schematic.md) works out its output from a formula you type, such as `speed * 2 + sin(time)`. This page lists what a formula can use.

## Names

Every name you make up (`speed`, `A`, `left_wheel`) becomes an input port on the node. Names can hold letters, digits and `_`, and capitals matter: `Speed` and `speed` are two inputs.

These names are built in and need no wire:

| Name | What it is |
|---|---|
| `time` | The current time, in seconds |
| `frame` | The current frame |
| `pi` | 3.14159… |
| `e` | 2.71828… |

## Operators

From the ones worked out last to the ones worked out first. Use brackets when in doubt.

| Operator | What it does |
|---|---|
| `a ? b : c` | `b` when `a` isn't 0, otherwise `c` |
| `a \|\| b` | 1 when either isn't 0 |
| `a && b` | 1 when neither is 0 |
| `a \| b`, `a & b` | Bits set in either, or in both |
| `==` `!=` | 1 when equal, or when different |
| `<` `<=` `>` `>=` | 1 when the comparison holds |
| `a << b`, `a >> b` | Moves the bits of `a` left or right by `b` places |
| `+` `-` | Adds, subtracts |
| `*` `/` | Multiplies, divides |
| `-a` `!a` | Turns the sign round; 1 when `a` is 0 |
| `a ^ b` | `a` to the power of `b` |
| `a!` | Factorial: `5!` is 120 |

The bit operators and the factorial need whole numbers. With anything else the formula has no answer, and what it drives is set to 0.

## Functions

Angles are in radians: `angle * pi / 180` turns degrees into radians.

| Function | What it gives |
|---|---|
| `sin(a)` `cos(a)` `tan(a)` | Sine, cosine, tangent |
| `asin(a)` `acos(a)` `atan(a)` | The angle with that sine, cosine or tangent |
| `atan2(y, x)` | The angle of the direction `x`, `y`, all the way round |
| `sinh` `cosh` `tanh` `asinh` `acosh` `atanh` | The hyperbolic ones |
| `exp(a)` `ln(a)` `log(a)` `log10(a)` `log2(a)` | e to the power of `a`, and logarithms; `log` is the same as `log10` |
| `sqrt(a)` `cbrt(a)` | Square root, cube root |
| `pow(a, b)` | `a` to the power of `b`, like `a ^ b` |
| `hypot(a, b)` | The length of the direction `a`, `b` |
| `abs(a)` `sign(a)` | Without its sign; -1, 0 or 1 |
| `floor(a)` `ceil(a)` | The whole number below, or above |
| `round(a)` | The nearest whole number; halves go away from 0 |
| `rint(a)` | The nearest whole number; halves go to the even one |
| `trunc(a)` `frac(a)` | The part before the decimal point, and the part after it |
| `mod(a, b)` | What's left after dividing, with the sign of `b`: `mod(-1, 4)` is 3 |
| `fmod(a, b)` | The same with the sign of `a`: `fmod(-1, 4)` is -1 |
| `clamp(a, low, high)` | `a` held between `low` and `high` |
| `min(…)` `max(…)` `sum(…)` `avg(…)` | The smallest, largest, total or average of any number of values |
| `noise(a)`, `noise(a, b)`, `noise(a, b, c)` | A smooth random value from -1 to 1 |

## Examples

| Formula | What it does |
|---|---|
| `mod(time, 1)` | Counts from 0 to 1 every second |
| `floor(a / step) * step` | Snaps `a` down to multiples of `step` |
| `a * a * (3 - 2 * a)` | Eases in and out while `a` goes from 0 to 1 |
| `atan2(x, z)` | Turns towards a point |
| `distance / radius` | Rolls a wheel |

A formula that has no answer, such as a division by zero, sets what it drives to 0.

## Related

- [Schematic](schematic.md)
