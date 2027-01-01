## What's new

- The fold arrows in the **Items** list and the other tree lists are light, like the names beside them, instead of nearly black. They have their own color, **Arrows**, in **Preferences > Display > Colors**.

## Build log

- Fold arrows shared the near-black "Arrows and Eyes" color, chosen when the lists were mid gray (Jason, 2027-01-01). `ColorId::ItemsArrows` follows Items Text by default; Hazy Gray and Pewter keep their measured dark arrow on their light lists. The eyes keep the dark color, as they are drawn over white. Test: `list_arrows_read_in_every_scheme`.
