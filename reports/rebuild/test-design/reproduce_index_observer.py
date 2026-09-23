#!/usr/bin/env python3
"""Disposable observation of the unchanged preservation helper, not product behavior."""
import hashlib
import json
import os
from pathlib import Path
import sys

repository = Path(sys.argv[1]).resolve()
output = Path(sys.argv[2]).resolve()
binary = repository / '.tools/intent/bin/intent'
helper = repository / 'tests/work_execution_support.py'
assert hashlib.sha256(helper.read_bytes()).hexdigest() == 'e49e51744f93cb3c3220a05d7e1981663a8717907ce16c5ba4e8f3e1caa7d5f8'
assert not output.exists()
sys.path.insert(0, str(repository / 'tests'))
os.environ['INTENT_WORK_TEST_BINARY'] = str(binary)
from work_execution_support import PublicWorkFixture, TEST_FILE, write_json

fixture = PublicWorkFixture()
fixture.setUp()
result = {'schema': 'intent-preservation-observer-observation/1',
          'helper_sha256': hashlib.sha256(helper.read_bytes()).hexdigest(),
          'binary_sha256': hashlib.sha256(binary.read_bytes()).hexdigest(),
          'limits': ['The fixture is disposable and uses the unchanged public-process helper.',
                     'No native product invocation occurs between a restored file and the recorded preservation snapshots.']}
try:
    request = fixture.path / 'core-init.json'
    write_json(request, {'root': str(fixture.repo), 'project': 'project.json'})
    fixture.cli('core', 'init', '--store', fixture.repo / 'intent-records', '--input', request)
    fixture.prepare_repository()
    fixture.create()
    file = fixture.repo / TEST_FILE
    original = file.read_bytes()
    fixture.git('status', '--porcelain')
    file.write_bytes(original + b'\n# Harmless owning-checkout fixture comment.\n')
    file.write_bytes(original)
    first = fixture.preserved()
    second = fixture.preserved()
    result['consecutive_without_product_action'] = {
        'first': first, 'second': second,
        'changed_fields': [key for key in first if first[key] != second[key]]}
    file.write_bytes(original + b'\n# Repeated harmless fixture comment.\n')
    file.write_bytes(original)
    fixture.git('status', '--porcelain')
    stabilized_first = fixture.preserved()
    stabilized_second = fixture.preserved()
    result['after_explicit_fixture_status'] = {
        'first': stabilized_first, 'second': stabilized_second,
        'changed_fields': [key for key in stabilized_first if stabilized_first[key] != stabilized_second[key]]}
    result['test_bytes_unchanged'] = file.read_bytes() == original
    result['binary_sha256_after'] = hashlib.sha256(binary.read_bytes()).hexdigest()
    output.write_text(json.dumps(result, indent=2) + '\n')
    print(json.dumps({key: value['changed_fields'] for key, value in result.items()
                      if isinstance(value, dict) and 'changed_fields' in value}))
finally:
    fixture.doCleanups()
