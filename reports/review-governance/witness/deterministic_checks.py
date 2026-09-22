"""Deterministic evidence collection for review-governance tick 3; no product edits."""
import ast
from collections import Counter
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[3]
OUT = Path(__file__).resolve().parent
WORK = Path('/Users/hareisu/Documents/Codex/2026-09-18/thinking-of-making-a-new-type/work/review-governance-2026-09-20')
CANDIDATE = ROOT / 'native/target/release/intent'
EXPECTED = '8b18a652d85e27dfc32de4bbc611ca5fe0376723ed37e43156ef11bbd7e4b31a'

def now():
    return datetime.now(timezone.utc).isoformat()

def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()

def read(path):
    return json.loads((ROOT / path).read_text())

def save(name, value):
    target = OUT / name
    with target.open('x') as stream:
        stream.write(json.dumps(value, indent=2) + '\n')
    return {'path': target.relative_to(ROOT).as_posix(), 'sha256': sha(target)}

def git(*args):
    return subprocess.check_output(['git', '--no-optional-locks', *args], cwd=ROOT)

def snapshot():
    freeze = read('reports/review-governance/reviews/frozen-baseline-v4.json')
    index = Path(git('rev-parse', '--git-path', 'index').decode().strip())
    if not index.is_absolute():
        index = ROOT / index
    paths = set(freeze['files']) | {
        '.allium-loop/review-governance.json', '.allium-loop/review-governance.trace.jsonl',
        'reports/review-governance/reviews/frozen-baseline-v4.json',
        'reports/review-governance/reviews/test-design-review-v4.json',
        'reports/review-governance/green-implementation-v4.json',
        'reports/review-governance/weed-result-v3.json',
        'reports/review-governance/reviews/weed-review-v3.json',
    }
    source = {p.relative_to(ROOT).as_posix(): sha(p) for p in sorted((ROOT / 'native/src').glob('*.rs'))}
    return {
        'created_at': now(), 'candidate': str(CANDIDATE), 'candidate_sha256': sha(CANDIDATE),
        'installed_binary_sha256': sha(ROOT / '.tools/intent/bin/intent'),
        'native_source_hashes': source, 'observed_files': {p: sha(ROOT / p) for p in sorted(paths)},
        'git_head': git('rev-parse', 'HEAD').decode().strip(),
        'git_refs_sha256': hashlib.sha256(git('show-ref')).hexdigest(),
        'git_index_sha256': sha(index),
        'git_status_sha256': hashlib.sha256(git('status', '--porcelain=v1', '-z')).hexdigest(),
    }

def begin():
    value = snapshot()
    assert value['candidate_sha256'] == EXPECTED
    freeze = read('reports/review-governance/reviews/frozen-baseline-v4.json')
    assert len(freeze['files']) == 121
    assert all(value['observed_files'][p] == h.removeprefix('sha256:') for p, h in freeze['files'].items())
    detail = read('reports/review-governance/reviews/weed-review-v3.json')
    assert value['native_source_hashes'] == detail['reviewed_end_hashes'] == detail['reviewed_start_hashes']
    print(json.dumps(save('before.json', value)))

def run_command(name, command):
    assert sha(CANDIDATE) == EXPECTED
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE='1')
    start = now()
    with (OUT / (name + '.stdout.txt')).open('xb') as stdout, (OUT / (name + '.stderr.txt')).open('xb') as stderr:
        result = subprocess.run(command, cwd=ROOT, env=env, stdout=stdout, stderr=stderr)
    record = {'command': command, 'cwd': str(ROOT), 'started_at': start, 'finished_at': now(),
              'exit_code': result.returncode, 'candidate_sha256': sha(CANDIDATE),
              'stdout_sha256': sha(OUT / (name + '.stdout.txt')), 'stderr_sha256': sha(OUT / (name + '.stderr.txt'))}
    print(json.dumps(save(name + '-execution.json', record)))
    if result.returncode:
        raise SystemExit(result.returncode)

# Only the pinned upstream vocabulary is supported. Every schema branch is
# checked before any document is accepted; upgrades cannot silently add rules.
KEYWORDS = {'$schema', '$id', 'title', 'description', 'type', 'required', 'properties',
            'additionalProperties', 'items', 'enum', 'const'}
TYPES = {'object': dict, 'array': list, 'string': str, 'integer': int}

def schema_vocabulary(schema):
    assert type(schema) is dict and set(schema) <= KEYWORDS, 'Unsupported schema keyword'
    assert schema.get('type') in {None, *TYPES}, 'Unsupported schema type'
    assert type(schema.get('additionalProperties', True)) is bool, 'Unsupported additionalProperties schema'
    if 'properties' in schema:
        assert type(schema['properties']) is dict
        for child in schema['properties'].values():
            schema_vocabulary(child)
    if 'items' in schema:
        schema_vocabulary(schema['items'])
    if 'required' in schema:
        assert type(schema['required']) is list and all(type(v) is str for v in schema['required'])
    if 'enum' in schema:
        assert type(schema['enum']) is list

def validate(value, schema, location='$'):
    kind = schema.get('type')
    assert kind is None or type(value) is TYPES[kind], 'Wrong type: ' + location
    assert 'const' not in schema or value == schema['const'], 'Wrong constant: ' + location
    assert 'enum' not in schema or value in schema['enum'], 'Wrong enumeration: ' + location
    if type(value) is dict:
        assert set(schema.get('required', [])) <= value.keys(), 'Missing required field: ' + location
        props = schema.get('properties', {})
        assert schema.get('additionalProperties', True) or set(value) <= set(props), 'Extra field: ' + location
        for key, item in value.items():
            if key in props:
                validate(item, props[key], location + '.' + key)
    if type(value) is list and 'items' in schema:
        for i, item in enumerate(value):
            validate(item, schema['items'], location + '[' + str(i) + ']')

def schema_evidence():
    lock = read('allium-workflow.lock.json')
    base = ROOT / lock['path']
    actual = {p.relative_to(base).as_posix(): sha(p) for p in sorted(base.rglob('*'))
              if p.is_file() and '__pycache__' not in p.parts}
    assert actual == lock['files'], 'Workflow vendor differs from pinned lock'
    schema_dir = base / 'skills/allium/references/schemas'
    schemas = {p.name.removesuffix('.schema.json'): json.loads(p.read_text()) for p in schema_dir.glob('*.schema.json')}
    for schema in schemas.values():
        schema_vocabulary(schema)
    rejected = []
    for label, action in [
        ('unknown-unused-keyword', lambda: schema_vocabulary({'type': 'object', 'properties': {'unused': {'minimum': 1}}})),
        ('unsupported-type', lambda: schema_vocabulary({'type': 'number'})),
        ('boolean-is-not-integer', lambda: validate(True, {'type': 'integer'})),
        ('missing-required', lambda: validate({}, {'required': ['needed']})),
        ('extra-property', lambda: validate({'extra': 1}, {'additionalProperties': False})),
        ('wrong-enum', lambda: validate('PASS', {'enum': ['FAIL']})),
        ('wrong-const', lambda: validate('weed', {'const': 'witness'})),
    ]:
        try:
            action()
        except AssertionError:
            rejected.append(label)
        else:
            raise AssertionError('Validator failed calibration: ' + label)
    ledger = read('.allium-loop/review-governance.json')
    trace = [json.loads(line) for line in (ROOT / '.allium-loop/review-governance.trace.jsonl').read_text().splitlines()]
    checked = []
    def check(value, name, source):
        validate(value, schemas[name])
        checked.append({'record': source, 'schema': name})
    check(ledger, 'ledger', '.allium-loop/review-governance.json')
    assert [t['tick'] for t in trace] == list(range(1, ledger['tick'] + 1)) == [1, 2, 3]
    for n, tick in enumerate(trace, 1):
        check(tick, 'trace-entry', '.allium-loop/review-governance.trace.jsonl:' + str(n))
        assert all(v >= 0 for v in [*tick['tests'].values(), *tick['open_questions'].values(), tick['uncovered_obligations']])
    for phase, record in ledger['last_results'].items():
        check(record, phase + '-result', 'ledger.last_results.' + phase)
    phase_paths = []
    for phase in ['tend', 'propagate', 'weed']:
        phase_paths.extend(sorted((ROOT / 'reports/review-governance').glob(phase + '-result*.json')))
    phase_paths.extend(ROOT / p for p in [
        'reports/review-governance/baselines/v1/reports/review-governance/propagate-result.json',
        'reports/review-governance/baselines/v2/reports/review-governance/propagate-result-v2.json',
        'reports/review-governance/baselines/v2/reports/review-governance/propagate-result.json'])
    for path in phase_paths:
        record = json.loads(path.read_text())
        check(record, record['phase'] + '-result', path.relative_to(ROOT).as_posix())
        assert record.get('open_questions', []) == []
    history_links = []
    for entry in ledger['phase_history']:
        path = ROOT / entry['record']
        if path not in phase_paths:
            # The first weed history item retains its detailed source review.
            # Its separate typed result is validated above, not conflated with it.
            assert entry['phase'] == 'weed' and entry['record'] == 'reports/review-governance/reviews/weed-review-v1.json'
            assert read(entry['record'])['verdict'] == read('reports/review-governance/weed-result.json')['verdict'] == 'dirty'
            history_links.append({'detail': entry['record'], 'typed_result': 'reports/review-governance/weed-result.json'})
    assert ledger['last_results']['tend'] == read('reports/review-governance/tend-result-v2.json')
    assert ledger['last_results']['propagate'] == read('reports/review-governance/propagate-result-v3.json')
    assert ledger['last_results']['weed'] == read('reports/review-governance/weed-result-v3.json')
    return {'validator': 'Fail-closed deterministic standard-library subset; not a general JSON Schema validator.',
            'workflow_lock_sha256': sha(ROOT / 'allium-workflow.lock.json'), 'vendor_files_verified': len(actual),
            'schemas': {p.name: sha(p) for p in sorted(schema_dir.glob('*.schema.json'))},
            'negative_calibrations_rejected': rejected, 'validated_records': checked, 'history_detail_links': history_links}

def preserved_methods(old_path, new_path):
    old_text, new_text = old_path.read_text(), new_path.read_text()
    old_tree, new_tree = ast.parse(old_text), ast.parse(new_text)
    old_class = next(n for n in old_tree.body if isinstance(n, ast.ClassDef) and n.name == 'ReviewGovernance')
    new_class = next(n for n in new_tree.body if isinstance(n, ast.ClassDef) and n.name == 'ReviewGovernance')
    old = {n.name: ast.get_source_segment(old_text, n) for n in old_class.body if isinstance(n, ast.FunctionDef)}
    new = {n.name: ast.get_source_segment(new_text, n) for n in new_class.body if isinstance(n, ast.FunctionDef)}
    assert all(new.get(name) == body for name, body in old.items()), 'Prior method source edited'
    new_class.body = [n for n in new_class.body if not isinstance(n, ast.FunctionDef) or n.name in old]
    assert ast.dump(old_tree, include_attributes=False) == ast.dump(new_tree, include_attributes=False), 'Prior module semantics changed outside added methods'
    return {'old': old_path.relative_to(ROOT).as_posix(), 'new': new_path.relative_to(ROOT).as_posix(),
            'prior_methods_identical': len(old), 'prior_test_cases': sum(n.startswith('test_') for n in old),
            'added_methods': sorted(set(new) - set(old)), 'remaining_module_ast_identical': True}

def static_checks():
    ledger = read('.allium-loop/review-governance.json')
    coverage = read('reports/review-governance/test-coverage.json')
    historical = read('reports/rust-migration/test-coverage.json')
    plan = read('reports/review-governance/allium-plan-v2.json')
    schemas = schema_evidence()
    propagate = ledger['last_results']['propagate']
    generated = {item['path']: item['hash'] for item in propagate['generated_tests']}
    assert ledger['generated_test_hashes'] == generated
    assert all('sha256:' + sha(ROOT / p) == h for p, h in generated.items())
    assert sha(ROOT / 'reports/rust-migration/test-coverage.json') == coverage['historical_manifest_sha256']
    original_tests = {p: h for p, h in historical['baseline_files'].items() if p.startswith('tests/')}
    assert len(historical['tests']) == coverage['legacy_test_count'] == 102
    assert all(sha(ROOT / p) == h for p, h in original_tests.items())
    tests = coverage['tests']
    assert len(tests) == coverage['new_test_count'] == 44
    ids = {t['id'] for t in tests}
    assert len(ids) == len(tests)
    mappings = coverage['planner_occurrences'] + coverage['manual_contract_items']
    assert Counter((x['id'], x['category'], x['source_construct']) for x in plan['obligations']) == Counter(
        (x['obligation'], x['category'], x['source_construct']) for x in coverage['planner_occurrences'])
    assert len(mappings) == len({x['obligation'] for x in mappings}) == 94
    assert all(x['tests'] and set(x['tests']) <= ids for x in mappings)
    assert {c for t in tests for c in t['cases']} == set(coverage['guide_cases']) == {'RG-' + str(n).zfill(2) for n in range(1, 27)}
    assert coverage['obligations'] == propagate['obligations'] == {'total': 94, 'covered': 94, 'uncovered': 0}
    assert coverage['uncovered_obligations'] == propagate['uncovered_obligations'] == []
    assert propagate['summary'] == ledger['reconciliation'] == '94 obligations, 94 covered, 0 uncovered'
    preservation = [preserved_methods(
        ROOT / 'reports/review-governance/baselines/v1/tests/test_review_governance.py',
        ROOT / 'reports/review-governance/baselines/v2/tests/test_review_governance.py'),
        preserved_methods(ROOT / 'reports/review-governance/baselines/v2/tests/test_review_governance.py',
                          ROOT / 'tests/test_review_governance.py')]
    runner_hash = sha(ROOT / 'tests/run_review_governance.py')
    assert all(sha(ROOT / ('reports/review-governance/baselines/' + version + '/tests/run_review_governance.py')) == runner_hash for version in ['v1', 'v2'])
    amendment = read('reports/review-governance/reviews/documentation-amendment.json')
    readme = (ROOT / 'README.md').read_bytes()
    inserted = amendment['readme']['exact_added_text'].encode()
    assert readme.count(inserted) == 1 and hashlib.sha256(readme.replace(inserted, b'', 1)).hexdigest() == amendment['readme']['before_sha256']
    assert hashlib.sha256(readme).hexdigest() == amendment['readme']['after_sha256']
    old_coverage = read('reports/review-governance/test-coverage-v1.json')
    old_coverage['baseline_files']['README.md'] = amendment['readme']['after_sha256']
    assert old_coverage == read('reports/review-governance/baselines/v1/reports/review-governance/test-coverage.json')
    reviews = [read('reports/review-governance/reviews/test-design-review-v' + str(v) + '.json') for v in range(1, 5)]
    assert [r['created_at'] for r in reviews] == sorted(r['created_at'] for r in reviews)
    for r in reviews:
        assert r['verdict'] == 'approved' and r['findings'] == [] and r['human_judgments'] == []
        assert r['reviewer']['id'] != r['reviewer']['test_author']
        assert r['reviewer']['authored_tests'] is False and r['reviewer']['authored_implementation'] is False
    assert reviews[2]['chronology']['corrective_review_after_first_implementation'] is True
    assert reviews[2]['chronology']['native_corrections_may_begin_only_after_this_approval'] is True
    assert reviews[3]['chronology']['after_145_case_green'] is True and reviews[3]['chronology']['before_native_fix'] is True
    assert read('reports/review-governance/green-implementation.json')['created_at'] < reviews[2]['created_at']
    assert read('reports/review-governance/green-implementation-v3.json')['created_at'] < reviews[3]['created_at']
    for stem in ['test-design-review', 'frozen-baseline']:
        assert sha(ROOT / ('reports/review-governance/reviews/' + stem + '.json')) == sha(ROOT / ('reports/review-governance/reviews/' + stem + '-v4.json'))
    source_questions = {}
    for name in ['specs/harness/review-governance.allium', 'reports/review-governance/baselines/v1/specs/harness/review-governance.allium']:
        source_questions[name] = re.findall(r'^\s*open\s+question\b.*', (ROOT / name).read_text(), re.M)
        assert source_questions[name] == []
    assert ledger['open_questions'] == [] and ledger['unresolved_review_findings'] == []
    trace = [json.loads(s) for s in (ROOT / '.allium-loop/review-governance.trace.jsonl').read_text().splitlines()]
    assert all(t['open_questions'] == {'blocking': 0, 'parked': 0} for t in trace)
    assert [t['tests']['passed'] for t in trace] == [137, 145, 146]
    assert [t['weed'] for t in trace] == ['dirty', 'dirty', 'clean']
    tool_lock = read('allium-tools.lock.json')
    install = read('.tools/allium/installation.json')
    assert all(install[k] == v for k, v in tool_lock.items())
    assert sha(ROOT / '.tools/allium/bin/allium') == install['sha256']
    for command in ['check', 'analyse']:
        execution = json.loads((OUT / ('allium-' + command + '-execution.json')).read_text())
        result = json.loads((OUT / ('allium-' + command + '.stdout.txt')).read_text())
        assert execution['exit_code'] == 0 and result['diagnostics'] == [] and result['findings'] == []
    before = json.loads((WORK / 'before.json').read_text())
    allowed = {'README.md', 'SPEC.md', 'TEST_REVIEW.md', 'WORKFLOW_SPEC.md', 'specs/harness/README.md',
               'native/src/cli.rs', 'native/src/workflow.rs', 'native/src/git_registry.rs', 'native/src/lib.rs', 'native/src/rpc.rs'}
    changed = [p for p, h in before['files'].items() if not (ROOT / p).is_file() or sha(ROOT / p) != h]
    assert not (set(changed) - allowed), 'Unexpected modification of a preexisting file'
    assert git('rev-parse', 'HEAD').decode().strip() == before['head'] and git('show-ref').decode() == before['refs']
    current = snapshot()
    assert current['git_index_sha256'] == before['index_sha256']
    evidence = {'schema': 'intent-deterministic-witness-checks/1', 'created_at': now(), 'candidate_sha256': EXPECTED,
                'schema_validation': schemas, 'generated_hashes': generated,
                'original_tests': {'cases': 102, 'source_and_helper_files_unchanged': len(original_tests)},
                'test_preservation': preservation, 'runner_unchanged_across_propagations': runner_hash,
                'coverage': {'planner_occurrences': len(plan['obligations']), 'manual_items': len(coverage['manual_contract_items']),
                             'obligations': propagate['obligations'], 'guide_cases': len(coverage['guide_cases']),
                             'limits': coverage['limits']},
                'documentation_amendment': {'inverse_bytes_match': True, 'only_coverage_readme_hash_changed': True,
                                           'record_sha256': sha(ROOT / 'reports/review-governance/reviews/documentation-amendment.json')},
                'review_chronology': [{'version': v, 'created_at': r['created_at'],
                                      'review_sha256': sha(ROOT / ('reports/review-governance/reviews/test-design-review-v' + str(v) + '.json')),
                                      'freeze_sha256': sha(ROOT / ('reports/review-governance/reviews/frozen-baseline-v' + str(v) + '.json'))}
                                     for v, r in enumerate(reviews, 1)],
                'source_open_questions': source_questions, 'trace': trace,
                'tool_installation': install, 'preexisting_preservation': {'files_checked': len(before['files']),
                    'authorized_existing_changes': changed, 'head_refs_index_unchanged': True},
                'scope': 'Deterministic validation of pinned typed records and exact bytes; no new semantic test-design or implementation review.'}
    print(json.dumps(save('static-checks.json', evidence)))

def finish():
    before = json.loads((OUT / 'before.json').read_text())
    after = snapshot()
    for field in ['candidate_sha256', 'installed_binary_sha256', 'native_source_hashes', 'observed_files',
                  'git_head', 'git_refs_sha256', 'git_index_sha256', 'git_status_sha256']:
        assert before[field] == after[field], 'Witness changed or raced with inputs: ' + field
    assert after['candidate_sha256'] == EXPECTED
    freeze = read('reports/review-governance/reviews/frozen-baseline-v4.json')
    assert all(after['observed_files'][p] == h.removeprefix('sha256:') for p, h in freeze['files'].items())
    current_coverage = read('reports/review-governance/test-coverage.json')
    historical = read('reports/rust-migration/test-coverage.json')
    expected_tests = [x['id'] for x in historical['tests'] + current_coverage['tests']]
    report = json.loads((OUT / 'tests.json').read_text())
    execution = json.loads((OUT / 'tests-execution.json').read_text())
    assert execution['exit_code'] == 0 and report['binary_sha256'] == EXPECTED
    assert report['tests_run'] == 146 and report['failures'] == report['errors'] == 0
    assert report['full_conformance_passes'] is True and report['scope'] == 'full'
    for field in ['selected_tests', 'started_tests', 'passed_tests']:
        assert Counter(report[field]) == Counter(expected_tests)
    for field in ['skipped', 'missing_or_unexecuted', 'unexpected_or_duplicate', 'baseline_changes', 'failures_and_errors']:
        assert report[field] == []
    ledger = read('.allium-loop/review-governance.json')
    assert ledger['tick'] == 3 and ledger['mode'] == 'spec-first'
    for evidence in [ledger['last_test_result'], ledger['final_implementation_review']]:
        path = evidence.get('report', evidence.get('record', evidence.get('path')))
        assert sha(ROOT / path) == evidence['sha256']
    for name in ['review', 'freeze']:
        assert sha(ROOT / ledger['reviewed_test_baseline'][name]) == ledger['reviewed_test_baseline'][name + '_sha256']
    weed = read('reports/review-governance/weed-result-v3.json')
    detail = read('reports/review-governance/reviews/weed-review-v3.json')
    assert ledger['last_results']['weed'] == weed and weed['verdict'] == detail['verdict'] == 'clean'
    assert weed['divergences'] == [] and detail['binary_sha256'] == EXPECTED
    assert detail['reviewed_start_hashes'] == detail['reviewed_end_hashes'] == after['native_source_hashes']
    for key in ['frozen_inputs', 'independent_observation', 'exact_release_acceptance']:
        assert sha(ROOT / detail[key]['path']) == detail[key]['sha256']
    prior_green = read('reports/review-governance/green-implementation-v4.json')
    assert prior_green['binary_sha256'] == EXPECTED and prior_green['full_conformance_passes'] is True
    assert len(prior_green['passed_tests']) == prior_green['tests_run'] == 146
    initial_red = read('reports/review-governance/red-before.json')
    first_corrective = read('reports/review-governance/red-corrective-v1.json')
    second_corrective = read('reports/review-governance/reviews/independent-shadow-red-v2.json')
    classifications = Counter(x['classification'] for x in initial_red['failures_and_errors'])
    assert classifications == {'meaningful-semantic-red': 1, 'unimplemented-public-interface': 34}
    assert initial_red['tests_run'] == initial_red['failures'] == 35 and initial_red['errors'] == 0 and initial_red['skipped'] == []
    assert first_corrective['tests_run'] == 8 and first_corrective['failures'] == 23 and first_corrective['errors'] == 0
    assert {x['test'].split(' (', 1)[0] for x in first_corrective['failures_and_errors']} == set(first_corrective['started_tests'])
    assert len(first_corrective['started_tests']) == 8
    assert first_corrective['skipped'] == first_corrective['baseline_changes'] == []
    assert second_corrective['tests_run'] == 1 and second_corrective['assertion_subcase_failures'] == 2
    assert second_corrective['errors'] == second_corrective['skips'] == 0 and second_corrective['classification'] == 'meaningful-semantic-red'
    red_ids = set(initial_red['started_tests']) | set(first_corrective['started_tests']) | {second_corrective['test']}
    assert red_ids == {x['id'] for x in current_coverage['tests']}
    for red, archive in [(initial_red, 'intent-before'), (first_corrective, 'intent-release-v1'), (second_corrective, 'intent-release-v2')]:
        assert sha(WORK / archive) == red['binary_sha256']
    review1 = read('reports/review-governance/reviews/test-design-review-v1.json')
    review3 = read('reports/review-governance/reviews/test-design-review-v3.json')
    review4 = read('reports/review-governance/reviews/test-design-review-v4.json')
    assert initial_red['created_at'] < review1['created_at'] < read('reports/review-governance/green-implementation.json')['created_at']
    assert first_corrective['created_at'] < review3['created_at'] < read('reports/review-governance/green-implementation-v3.json')['created_at']
    assert second_corrective['observed_at'] < review4['created_at'] < prior_green['created_at']
    semantic = review1['independent_semantic_red']
    assert semantic['commands'][-2]['summary']['passing-tests'] == 22
    assert semantic['commands'][-1]['adoption'] == 'ready-for-decision' and semantic['commands'][-1]['blockers'] == []
    baseline_deltas = []
    previous = None
    for version in ['v1', 'v2', 'current']:
        prefix = 'reports/review-governance/baselines/' + version + '/' if version != 'current' else ''
        cov = read(prefix + 'reports/review-governance/test-coverage.json')
        prop = read(prefix + 'reports/review-governance/propagate-result.json')
        for item in prop['generated_tests']:
            assert 'sha256:' + sha(ROOT / prefix / item['path']) == item['hash']
        if previous:
            delta = {p for p in previous['baseline_files'].keys() | cov['baseline_files'].keys()
                     if previous['baseline_files'].get(p) != cov['baseline_files'].get(p)}
            expected = {'tests/test_review_governance.py'} | ({'specs/harness/review-governance.allium', 'REVIEW_GOVERNANCE.md'} if version == 'v2' else set())
            assert delta == expected
            baseline_deltas.append({'to': version, 'changed_inputs': sorted(delta)})
        previous = cov
    after_ref = save('after.json', after)
    red_ref = save('red-history.json', {
        'schema': 'intent-witness-red-history/1', 'created_at': now(),
        'result': 'inconclusive', 'best_effort': True,
        'all_new_case_ids_accounted_for': 44, 'semantic_red_cases': 10,
        'initial': {'cases': 35, 'semantic_red': 1, 'missing_interfaces': 34,
                    'report_sha256': sha(ROOT / 'reports/review-governance/red-before.json')},
        'first_corrective': {'cases': 8, 'assertion_subcase_failures': 23,
                             'report_sha256': sha(ROOT / 'reports/review-governance/red-corrective-v1.json')},
        'second_corrective': {'cases': 1, 'assertion_subcase_failures': 2,
                              'report_sha256': sha(ROOT / 'reports/review-governance/reviews/independent-shadow-red-v2.json')},
        'scope': 'Every new case has a retained pre-green failure, but semantic-red evidence is unavailable for34 initial cases rejected by missing interfaces. Such errors are not counted as semantic falsification; complete per-test semantic red-before-green remains unproven.',
        'chronology': 'Each retained final red precedes its independently approved review/freeze and corresponding green candidate. Earlier draft setup errors are excluded from this evidence.',
        'baseline_deltas_after_approved_propagation': baseline_deltas,
        'saved_old_binary_hashes_verified': True,
    })
    for source, name in [('.allium-loop/review-governance.json', 'ledger.json'),
                         ('.allium-loop/review-governance.trace.jsonl', 'trace.jsonl')]:
        with (OUT / name).open('xb') as stream:
            stream.write((ROOT / source).read_bytes())
    retained = {p.relative_to(ROOT).as_posix(): sha(p) for p in sorted(OUT.iterdir()) if p.is_file()}
    manifest = save('evidence-manifest.json', {
        'schema': 'intent-witness-evidence/1', 'created_at': now(), 'goal_slug': 'review-governance', 'tick': 3,
        'witness': '/root/allium_review_integration_design', 'candidate_sha256': EXPECTED,
        'frozen_baseline': {'path': 'reports/review-governance/reviews/frozen-baseline-v4.json',
                            'sha256': sha(ROOT / 'reports/review-governance/reviews/frozen-baseline-v4.json'), 'verified_files': 121},
        'native_files_unchanged': len(after['native_source_hashes']), 'evidence': retained,
        'authority': 'Trusted declared local records and content hashes, not authenticated identity or committed approval.',
        'execution_limits': 'Deterministic rerun and retained-record checks only. No source, generated test, spec, Git ref/index/HEAD, or installed binary changed. No model-heavy phase rerun.',
        'collector_note': 'Collector setup accounted for the original detailed-weed history link, separate review/freeze path and hash fields, and subtest suffixes when counting corrective cases. These were evidence-layout handling corrections; no product input or conformance assertion was changed.'})
    static_sha = sha(OUT / 'static-checks.json')
    checks = [
        {'name': 'tests-pass', 'result': 'pass', 'ground_truth': 'Independent runner exit0;146/146 distinct cases passed (102 original +44 governance),0 failures/errors/skips or changed baseline. reports/review-governance/witness/tests.json sha256:' + sha(OUT / 'tests.json')},
        {'name': 'no-test-weakened', 'result': 'pass', 'ground_truth': 'Current generated hashes match ledger and propagation;121 frozen inputs and20 native source hashes unchanged before/after. Prior35 then43 cases and helpers retain exact method bytes and module semantics; runner and102 original tests unchanged. static-checks.json sha256:' + static_sha},
        {'name': 'coverage', 'result': 'pass', 'ground_truth': 'Reconciled76 planner occurrences +18 explicit contract items =94 obligations,94 covered,0 uncovered; all26 guide cases map to existing tests. This is finite operational coverage, not formal completeness. static-checks.json sha256:' + static_sha},
        {'name': 'weed-verdict', 'result': 'pass', 'ground_truth': 'Retained final typed weed is clean with0 divergences and exact candidate/source hashes. reports/review-governance/weed-result-v3.json sha256:' + sha(ROOT / 'reports/review-governance/weed-result-v3.json') + '; detail sha256:' + sha(ROOT / 'reports/review-governance/reviews/weed-review-v3.json') + '. No model-heavy review repeated.'},
        {'name': 'open-questions', 'result': 'pass', 'ground_truth': 'Current and retained original spec have0 open-question declarations; all retained typed phases and all3 trace ticks report0 blocking/parked questions; approved reviews have no unresolved judgments. No recorded downgrade.'},
        {'name': 'phase-schemas', 'result': 'pass', 'ground_truth': '42 pinned workflow files match lock; all7 schema vocabularies checked fail-closed;18 phase/ledger/trace records validate, with7 negative validator calibrations rejected. static-checks.json sha256:' + static_sha},
        {'name': 'allium-structure', 'result': 'pass', 'ground_truth': 'Pinned Allium3.6.1 binary hash matches installation and lock; independent check/analyse exit0 with empty diagnostics/findings. Retained stdout/execution hashes in reports/review-governance/witness/evidence-manifest.json.'},
        {'name': 'preservation-and-chronology', 'result': 'pass', 'ground_truth': 'Original640-file observation permits only10 authorized existing-file changes; original historical tests/reports and current121-file freeze match. Initial review, later docs-only amendment, and two corrective reviews remain versioned with explicit chronology. Witness left HEAD/refs/index/status and installed binary unchanged. after.json sha256:' + after_ref['sha256']},
        {'name': 'convergence', 'result': 'pass', 'ground_truth': 'Tick3 spec-first: independent146 green, retained weed clean,0 uncovered obligations,0 blocking questions, no unresolved findings. Candidate sha256:' + EXPECTED + '. Distill freshness is inapplicable to spec-first.'},
        {'name': 'red-before-green', 'result': 'inconclusive', 'ground_truth': 'Best-effort partial evidence:10 semantic-red cases (1 initial +8 first correction +1 second correction);34 initial missing-interface failures are explicitly not semantic reds. Every new case has retained pre-green failure chronology, but per-case semantic falsification is unproven for those34. red-history.json sha256:' + red_ref['sha256']},
    ]
    result = {'phase': 'witness', 'verdict': 'PASS', 'checks': checks, 'violations': [],
              'record_path': '.allium-loop/review-governance.witness.json',
              'summary': 'witness: PASS; review-governance tick3;146/146 tests;9 checks passed; best-effort semantic red incomplete for34 initial interface cases. Evidence sha256:' + manifest['sha256']}
    witness_schema = read('vendor/allium/skills/allium/references/schemas/witness-result.schema.json')
    schema_vocabulary(witness_schema)
    validate(result, witness_schema)
    raw = (json.dumps(result, indent=2) + '\n').encode()
    for path in [ROOT / result['record_path'], ROOT / 'reports/review-governance/witness-result.json']:
        with path.open('xb') as stream:
            stream.write(raw)
        assert path.read_bytes() == raw
    print(json.dumps({'record_sha256': hashlib.sha256(raw).hexdigest(), 'evidence': manifest,
                      'verdict': result['verdict'], 'tests': 146}))

def main():
    mode = sys.argv[1]
    if mode == 'begin':
        begin()
    elif mode == 'tests':
        run_command('tests', [sys.executable, 'tests/run_review_governance.py', '--binary', str(CANDIDATE),
                              '--output', str(OUT / 'tests.json')])
    elif mode in ('check', 'analyse'):
        run_command('allium-' + mode, [str(ROOT / '.tools/allium/bin/allium'), mode,
                                       'specs/harness/review-governance.allium'])
    elif mode == 'static':
        static_checks()
    elif mode == 'finish':
        finish()
    else:
        raise SystemExit('Unknown deterministic observation mode')

if __name__ == '__main__':
    main()
