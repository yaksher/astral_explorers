"""Check both independently built inputs and explicitly reject crossed identities."""
from pathlib import Path
import sys

from capture import check_build
from export import digest, need
from reader import inputs


def reject(call,*args):
    try:
        call(*args)
    except ValueError as e:
        need('source revision mismatch' in str(e),f'unexpected error {e}')
        return
    raise ValueError('accepted a different source revision')


def verify(root,revision,wrong):
    info=inputs(root/'run',revision)
    reject(inputs,root/'run',wrong)
    for arm in ('control','probe'):
        exe,manifest=check_build(root,arm,revision)
        reject(check_build,root,arm,wrong)
        need(digest(exe)==info['binary'][arm] and manifest['scene']==info['scene'],'capture identity')
        if arm=='probe':
            need(all(manifest['files'][k]==v for k,v in info['private'].items()),'hook mismatch')
        print(revision,arm,len(manifest['files']),digest(exe),'wrong revision rejected')
    return info['controls']


if __name__=='__main__':
    a,ra,b,rb=sys.argv[1:]
    need(ra!=rb,'provide distinct revisions')
    first=verify(Path(a),ra,rb)
    second=verify(Path(b),rb,ra)
    need(first==second,'each input verified, different controls between revisions')
    print('matching controls',first)
