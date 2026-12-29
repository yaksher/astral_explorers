from capture import *

identity()
for arm in arms:
    for case in ['500', '250']:
        launch(root/'scene'/arm/case,arm,case,'scene')
identity()
