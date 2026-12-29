"""Keep subsequent candidates and their reports separate from earlier runs."""
import os
from pathlib import Path

here = Path(__file__).resolve().parent
root = here.parents[2]
narrow = os.getenv('NARROW_REFILL') == '1'
work = root / 'target' / ('narrow' if narrow else 'study')
report = here / 'narrow' if narrow else here
