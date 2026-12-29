## Build log

- Split `item_put_of` (one `operandi.put_items` entry, 235 code lines) into
  small functions in `operandi-python/src/put_entry.rs`; nothing behaves
  differently. A throwaway test ran 8,318 entries, good and bad, through the
  old and the new code: same result or same error text every time.
