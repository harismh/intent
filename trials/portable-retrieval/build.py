"""Build native trial targets. Toolchain paths/caches may be overridden by env."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
root=Path(__file__).resolve().parent
lang=sys.argv[1]
out=root/'.build'/lang;out.mkdir(parents=True,exist_ok=True)
if lang=='go':
    tool=os.environ.get('GO',shutil.which('go'))
    if not tool:raise SystemExit('set GO to a Go >=1.25 executable')
    env={**os.environ,'GOTOOLCHAIN':'local','GOCACHE':os.environ.get('GOCACHE',str(root/'.build/go-cache')),'GOTELEMETRY':'off'}
    subprocess.run([tool,'build','-o',str(out/'retrieval'),'.'],cwd=root/'implementations/go',env=env,check=True)
elif lang=='rust':
    env={**os.environ,'CARGO_TARGET_DIR':str(root/'.build/rust-target')}
    subprocess.run([os.environ.get('CARGO','cargo'),'build','--offline','--locked'],cwd=root/'implementations/rust',env=env,check=True)
    shutil.copy2(root/'.build/rust-target/debug/retrieval',out/'retrieval')
else:raise SystemExit('choose go or rust')
