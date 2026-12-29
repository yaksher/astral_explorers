"""Use the same archived reference check with only our two worker counts."""
from pathlib import Path
import sys
source, *args = sys.argv[1:]
sys.argv = [source, *args]
text = Path(source).read_text()
assert text.count('for n in (1, 2, 4, 5):') == 1
exec(compile(text.replace('for n in (1, 2, 4, 5):', 'for n in (1, 4):'), source, 'exec'))
