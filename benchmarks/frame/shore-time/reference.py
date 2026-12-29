"""Independent ordinary build alignment at all 181 frames plus replayed outputs."""
from control import capture, cases, finish, prior, root, timeline

for case in cases:
    print('ordinary',case,flush=True)
    path = root/'checks/ordinary'/case
    capture.launch(path,'ordinary',case,'timeline')
    timeline(path,case)
    ref = prior/'checks/base'/case/'timeline'
    finish(path,ref/'frame.kfr',ref/'frame.png')
print('verified')
