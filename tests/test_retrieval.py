"""Compact delivery must not weaken the meaning of the graph it references."""
import base64
import copy
import importlib
import json
from collections import Counter
from unittest.mock import patch
import test_workflow
from intent import workflow
from intent.catalog import read_json
from intent.context_graph import build, context, check_context
from intent.errors import IntentError
from intent.graph import digest
from intent.service import write_json
from support import Fixture


def wire(value):
    return (json.dumps(value, indent=2) + '\n').encode('utf-8')


class Retrieval(Fixture):
    prepare_native = test_workflow.Workflow.prepare_native
    witness = test_workflow.Workflow.witness
    receipt = test_workflow.Workflow.receipt

    def api(self):
        # Missing public API is a behavior assertion in the preimplementation red run.
        import importlib.util
        self.assertIsNotNone(importlib.util.find_spec('intent.retrieval'), 'Compact retrieval API is not implemented')
        return importlib.import_module('intent.retrieval')

    def graph(self, run=False):
        g, ts, evidence = self.bundle(run)
        return build(g, ts, evidence)

    def pages(self, graph, packet, resource, budget=4096):
        api = self.api(); cursor = None; rows = []; offset = 0
        for _ in range(1000):
            page = api.read(graph, packet, resource, cursor=cursor, max_bytes=budget)
            self.assertLessEqual(len(wire(page)), budget)
            self.assertEqual(page['offset'], offset)
            self.assertEqual(page['resource'], resource)
            self.assertEqual(page['graph_fingerprint'], graph['fingerprint'])
            self.assertEqual(page['packet_id'], packet['id'])
            self.page_contract(page, packet, budget, resource)
            rows.extend(page['items']); offset += len(page['items'])
            cursor = page['next_cursor']
            if cursor is None:
                self.assertEqual(offset, page['total']); return rows
            self.assertTrue(page['items'], 'A nonterminal list page must advance')
        self.fail('Pagination did not terminate')

    def page_contract(self, page, packet, budget, resource):
        self.assertEqual(page['schema'], 'intent-context-page/1')
        self.assertIsInstance(page['encoding'], str);self.assertTrue(page['encoding'].strip())
        self.assertEqual(page['query_id'], packet['query_id'])
        self.assertEqual(page['max_bytes'], budget)
        self.assertEqual(page['packet_id'], packet['id'])
        self.assertEqual(page['graph_fingerprint'], packet['graph_fingerprint'])
        self.assertEqual(page['resource'], resource)
        self.assertEqual(page['id'], digest({k:v for k,v in page.items() if k!='id'}))

    def packet_contract(self, packet, graph, focus, purpose='design', max_definitions=None, budget=16384):
        self.assertEqual(packet['purpose'],purpose);self.assertEqual(packet['focus'],sorted(focus))
        self.assertEqual(packet['max_definitions'],max_definitions);self.assertEqual(packet['max_bytes'],budget)
        self.assertEqual(packet['graph_fingerprint'],graph['fingerprint'])
        head=next((n['data']['basis_id'] for n in graph['nodes'] if n['id']==graph['roots']['accepted_head']),None)
        self.assertEqual(packet['basis_id'],head)
        self.assertEqual(packet['index']['offset'],0)
        self.assertEqual(packet['index']['total'],packet['closure']['node_count'])

    def node_text(self, graph, packet, identity, budget=32768):
        cursor=None; chunks=[]; offset=0
        for _ in range(1000):
            page=self.api().read(graph,packet,'node:'+identity,cursor=cursor,max_bytes=budget)
            self.page_contract(page,packet,budget,'node:'+identity)
            self.assertLessEqual(len(wire(page)),budget); self.assertEqual(page['encoding'],'json-text')
            self.assertEqual(page['offset'],offset); chunks.append(page['text']); offset+=len(page['text'])
            cursor=page['next_cursor']
            if cursor is None:
                self.assertEqual(offset,page['total']); return ''.join(chunks)
            self.assertTrue(page['text'])
        self.fail('Node retrieval did not terminate')

    def test_compact_packet_is_small_and_preserves_retrievable_scope(self):
        """QUERY-03: delivery is compact while preserving all selected nodes, edges, scope and provenance."""
        api=self.api(); graph=self.graph(True); full=context(graph,['billing.issue'],'implementation')
        packet=api.compact(graph,['billing.issue'],'implementation',max_bytes=8192)
        self.packet_contract(packet,graph,['billing.issue'],'implementation',budget=8192)
        self.assertEqual(packet['schema'],'intent-agent-context/3')
        self.assertNotIn('graph',packet); self.assertNotIn('work',packet)
        self.assertLessEqual(len(wire(packet)),8192)
        self.assertTrue(packet['closure']['complete'])
        self.assertEqual(packet['authority'],{'adopt':False,'merge':False,'deploy':False,'external_actions':False})
        self.assertEqual(packet['max_bytes'],8192)
        self.assertEqual(packet['id'],digest({k:v for k,v in packet.items() if k!='id'}))
        self.assertEqual(packet['closure'],{'complete':True,'scope_count':len(full['scope']),
                         'node_count':len(full['graph']['nodes']),'edge_count':len(full['graph']['edges']),
                         'frontier_count':0,'frontier_reasons':{}})
        self.assertEqual(check_context(packet,graph)['status'],'current')
        rows=self.pages(graph,packet,'index'); expected={n['id']:n for n in full['graph']['nodes']}
        self.assertEqual(len(rows),len(expected)); self.assertEqual({r['ref'] for r in rows},set(expected))
        ordering=lambda node:(0 if node['kind']=='definition' and node['data']['intent_id']=='billing.issue'
                              else 1 if node['kind']=='definition' else 2,node['kind'],node['id'])
        self.assertEqual([r['ref'] for r in rows],[n['id'] for n in sorted(expected.values(),key=ordering)])
        self.assertEqual(rows[0]['ref'],next(n['id'] for n in expected.values() if n['kind']=='definition' and n['data']['intent_id']=='billing.issue'))
        self.assertEqual(self.pages(graph,packet,'scope'),full['scope'])
        self.assertEqual(self.pages(graph,packet,'edges'),full['graph']['edges'])
        self.assertEqual(self.pages(graph,packet,'frontier'),[])
        for row in rows:
            self.assertEqual(row['kind'],expected[row['ref']]['kind'])
            self.assertEqual(row['provenance'],expected[row['ref']]['provenance'])
            encoded=json.dumps(expected[row['ref']],sort_keys=True,separators=(',',':'),ensure_ascii=False)
            self.assertEqual(row['bytes'],len(encoded.encode('utf-8')))
            self.assertIs(type(row['label_truncated']),bool)
        self.assertNotIn('arithmetic.sum',self.pages(graph,packet,'scope'))
        foreign=next(n['id'] for n in graph['nodes'] if n['kind']=='definition' and n['data']['intent_id']=='arithmetic.sum')
        with self.assertRaises(IntentError): api.read(graph,packet,'node:'+foreign)

    def test_initial_index_cursor_continues_without_skipping(self):
        """QUERY-04: the initial byte-bounded index and continuation pages form one exact sequence."""
        api=self.api(); graph=self.graph(); packet=api.compact(graph,['billing.issue'],max_bytes=2048)
        self.assertLessEqual(len(wire(packet)),2048)
        rows=list(packet['index']['items']); cursor=packet['index']['next_cursor']; self.assertIsNotNone(cursor)
        self.assertTrue(packet['closure']['complete'], 'Delivery pagination is not a semantic frontier')
        for _ in range(1000):
            if cursor is None:break
            page=api.read(graph,packet,'index',cursor=cursor,max_bytes=2048)
            self.assertLessEqual(len(wire(page)),2048); self.assertEqual(page['offset'],len(rows))
            self.assertTrue(page['items']); rows.extend(page['items']); cursor=page['next_cursor']
        else:self.fail('Initial index continuation did not terminate')
        self.assertEqual(rows,self.pages(graph,packet,'index'))
        self.assertEqual(len(rows),packet['closure']['node_count'])
        self.assertEqual(api.compact(graph,['billing.issue'],max_bytes=2048),packet)

    def test_every_selected_node_including_receipts_roundtrips(self):
        """QUERY-03: sources, work, observations and full receipts remain exactly fetchable, not just definitions."""
        api=self.api(); receipt=self.receipt(focus=['billing.issue'],targets=['python'])
        g,ts,evidence=self.bundle(True)
        graph=build(g,ts,evidence,loops=[(receipt,'current')])
        full=context(graph,['billing.issue']);packet=api.compact(graph,['billing.issue'])
        kinds={n['kind'] for n in full['graph']['nodes']}
        self.assertTrue({'source','binding','observation','evidence_run','work','loop_run'}<=kinds)
        for node in full['graph']['nodes']:
            text=self.node_text(graph,packet,node['id'])
            self.assertEqual(text,json.dumps(node,sort_keys=True,separators=(',',':'),ensure_ascii=False))
            self.assertEqual(json.loads(text),node)

    def test_large_unicode_node_is_losslessly_chunked(self):
        """QUERY-03 QUERY-04: a single oversized source body stays retrievable exactly within wire limits."""
        api=self.api(); catalog=read_json(self.project/'catalog.json')
        catalog['goals'][0]['meaning']='雪😀 quote " newline\n' * 1200
        write_json(self.project/'catalog.json',catalog)
        graph=self.graph(); packet=api.compact(graph,['billing.refinement.issue'],max_bytes=4096)
        full=context(graph,['billing.refinement.issue'])
        node=next(n for n in full['graph']['nodes'] if n['kind']=='definition' and n['data']['intent_id']==catalog['goals'][0]['id'])
        resource='node:'+node['id']; cursor=None; chunks=[]; offset=0
        for _ in range(1000):
            page=api.read(graph,packet,resource,cursor=cursor,max_bytes=4096)
            self.page_contract(page,packet,4096,resource)
            self.assertLessEqual(len(wire(page)),4096); self.assertEqual(page['encoding'],'json-text')
            self.assertEqual(page['offset'],offset); chunks.append(page['text']); offset+=len(page['text'])
            cursor=page['next_cursor']
            if cursor is None: self.assertEqual(offset,page['total']); break
            self.assertTrue(page['text'])
        else: self.fail('Node retrieval did not terminate')
        self.assertGreater(len(chunks),1); self.assertEqual(json.loads(''.join(chunks)),node)
        self.assertEqual(''.join(chunks),json.dumps(node,sort_keys=True,separators=(',',':'),ensure_ascii=False))

    def test_delivery_and_semantic_frontiers_remain_distinct(self):
        """QUERY-02 QUERY-04: delivering every page cannot hide a definition budget or unresolved catalog."""
        api=self.api(); graph=self.graph(); packet=api.compact(graph,['billing.issue'],'implementation',1,max_bytes=2048)
        self.packet_contract(packet,graph,['billing.issue'],'implementation',max_definitions=1,budget=2048)
        self.assertFalse(packet['closure']['complete'])
        frontier=self.pages(graph,packet,'frontier')
        self.assertTrue(any(row['reason']=='definition-budget' for row in frontier))
        self.assertEqual(packet['closure']['frontier_count'],len(frontier))
        self.assertEqual(frontier,context(graph,['billing.issue'],'implementation',1)['graph']['frontier'])
        self.assertEqual(packet['closure']['frontier_reasons'],dict(Counter(r['reason'] for r in frontier)))
        self.assertIn('incomplete_context',check_context(packet,graph)['reasons'])
        catalog=read_json(self.project/'catalog.json');catalog['refinements'][0]['obligations'].append('missing.behavior')
        write_json(self.project/'catalog.json',catalog)
        graph=self.graph(); packet=api.compact(graph,['billing.refinement.issue'])
        self.assertFalse(packet['closure']['complete'])
        frontier=self.pages(graph,packet,'frontier')
        self.assertEqual(frontier,context(graph,['billing.refinement.issue'])['graph']['frontier'])
        self.assertTrue({'unresolved-reference','unresolved-meaning'}<={r['reason'] for r in frontier})
        self.assertEqual(packet['closure']['frontier_count'],len(frontier))
        self.assertEqual(packet['closure']['frontier_reasons'],dict(Counter(r['reason'] for r in frontier)))
        self.assertIn('incomplete_context',check_context(packet,graph)['reasons'])

    def test_packet_tampering_and_stale_graphs_are_rejected(self):
        """QUERY-02 QUERY-04: changed pins or a self-rehashed compact omission cannot appear current."""
        api=self.api(); graph=self.graph(); packet=api.compact(graph,['billing.issue'])
        for field,value in [('authority',{**packet['authority'],'adopt':True}),('index',{**packet['index'],'items':[]})]:
            bad=copy.deepcopy(packet);bad[field]=value;bad['id']=digest({k:v for k,v in bad.items() if k!='id'})
            with self.assertRaises(IntentError):check_context(bad,graph)
            with self.assertRaises(IntentError):api.read(graph,bad,'scope')
        self.edit('implementations/python/python_app.py','from decimal import Decimal, localcontext','from decimal import Decimal, localcontext\n# target changed')
        newer=self.graph()
        self.assertIn('graph_changed',check_context(packet,newer)['reasons'])
        with self.assertRaises(IntentError):api.read(newer,packet,'index')

    def test_cursor_and_budget_validation(self):
        """QUERY-04: cursors cannot be reused across resources or queries; invalid positions fail explicitly."""
        api=self.api(); graph=self.graph(); packet=api.compact(graph,['billing.issue'],max_bytes=2048)
        cursor=packet['index']['next_cursor']; self.assertIsNotNone(cursor)
        other=api.compact(graph,['arithmetic.sum'],max_bytes=2048)
        with self.assertRaises(IntentError):api.read(graph,other,'index',cursor=cursor)
        with self.assertRaises(IntentError):api.read(graph,packet,'scope',cursor=cursor)
        with self.assertRaises(IntentError):api.read(graph,packet,'missing-resource')
        with self.assertRaises(IntentError):api.read(graph,packet,'index',cursor='not a cursor')
        for other_query in (api.compact(graph,['billing.issue'],'history'),api.compact(graph,['billing.issue'],max_definitions=1)):
            with self.assertRaises(IntentError):api.read(graph,other_query,'index',cursor=cursor)
        first=api.read(graph,packet,'index',cursor=cursor,max_bytes=2048)
        self.assertEqual(first,api.read(graph,packet,'index',cursor=cursor,max_bytes=2048))
        wider=api.read(graph,packet,'index',cursor=cursor,max_bytes=8192)
        self.assertEqual(first['offset'],wider['offset'])
        self.assertEqual(wider['items'][:len(first['items'])],first['items'])
        tail=list(wider['items']);next_cursor=wider['next_cursor']
        self.page_contract(wider,packet,8192,'index');self.assertLessEqual(len(wire(wider)),8192)
        for _ in range(1000):
            if next_cursor is None:break
            page=api.read(graph,packet,'index',cursor=next_cursor,max_bytes=4096)
            self.page_contract(page,packet,4096,'index');self.assertLessEqual(len(wire(page)),4096)
            self.assertEqual(page['offset'],first['offset']+len(tail));self.assertTrue(page['items'])
            tail.extend(page['items']);next_cursor=page['next_cursor']
        else:self.fail('Changed-budget continuation did not terminate')
        self.assertEqual(tail,self.pages(graph,packet,'index')[first['offset']:])
        for budget in (0,1,2047,True,1048577,2048.0,'4096'):
            with self.assertRaises(IntentError):api.compact(graph,['billing.issue'],max_bytes=budget)
            with self.assertRaises(IntentError):api.read(graph,packet,'index',max_bytes=budget)
        token=json.loads(base64.urlsafe_b64decode(cursor+'='*(-len(cursor)%4)))
        bad={**token,'offset':token['offset']+1}
        encoded=base64.urlsafe_b64encode(json.dumps(bad).encode()).decode().rstrip('=')
        with self.assertRaises(IntentError):api.read(graph,packet,'index',cursor=encoded)
        for offset in (-1,True,10**9):
            bad={**token,'offset':offset};bad['id']=digest({k:v for k,v in bad.items() if k!='id'})
            encoded=base64.urlsafe_b64encode(json.dumps(bad).encode()).decode().rstrip('=')
            with self.assertRaises(IntentError):api.read(graph,packet,'index',cursor=encoded)
        huge=api.compact(graph,['billing.issue'],max_bytes=1048576)
        self.assertLessEqual(len(wire(huge)),1048576)
        self.assertLessEqual(len(wire(api.read(graph,huge,'index',max_bytes=1048576))),1048576)

    def test_oversized_headers_entries_and_long_labels(self):
        """QUERY-04: valid budgets fail explicitly for indivisible content; shortened labels remain marked hints."""
        api=self.api();catalog=read_json(self.project/'catalog.json');long_id='aaa.'+'雪'*1200
        catalog['goals'][0]['id']=long_id;catalog['refinements'][0]['goal']=long_id
        write_json(self.project/'catalog.json',catalog);graph=self.graph()
        with self.assertRaisesRegex(IntentError,'[Bb]udget'):api.compact(graph,[long_id],max_bytes=2048)
        packet=api.compact(graph,['billing.refinement.issue'],max_bytes=4096)
        with self.assertRaisesRegex(IntentError,'[Bb]udget'):api.read(graph,packet,'scope',max_bytes=2048)
        self.assertIn(long_id,self.pages(graph,packet,'scope',budget=32768))
        goal=next(n for n in graph['nodes'] if n['kind']=='definition' and n['data']['intent_id']==long_id)
        row=next(r for r in self.pages(graph,packet,'index') if r['ref']==goal['id'])
        self.assertTrue(row['label_truncated']);self.assertLess(len(row['label']),len(long_id))
        self.assertEqual(json.loads(self.node_text(graph,packet,goal['id'])),goal)

    def test_history_keeps_contexts_and_definition_revisions(self):
        """QUERY-01 QUERY-03: compact history retains distinct revisions and exact contextual edge membership."""
        api=self.api(); self.init_repo(); self.accept()
        from intent import git_registry as store
        before=store.graph(self.project,'HEAD'); old=api.compact(before,['billing.issue'],'history')
        self.edit('specs/billing/invoices.allium','invoice.amount.amount >= 0','invoice.amount.amount >= -1')
        self.repin_reviewed_tests();self.commit();self.accept()
        graph=store.graph(self.project,'HEAD');packet=api.compact(graph,['billing.issue'],'history')
        self.packet_contract(packet,graph,['billing.issue'],'history')
        self.assertIn('accepted_basis_changed',check_context(old,graph)['reasons'])
        full=context(graph,['billing.issue'],'history')
        rows=self.pages(graph,packet,'index'); refs={r['ref'] for r in rows}
        versions=[n for n in full['graph']['nodes'] if n['kind']=='definition' and n['data']['intent_id']=='billing.issue']
        self.assertEqual(len(versions),2);self.assertTrue({n['id'] for n in versions}<=refs)
        self.assertEqual(self.pages(graph,packet,'edges'),full['graph']['edges'])
        for node in full['graph']['nodes']:
            self.assertEqual(self.node_text(graph,packet,node['id']),json.dumps(node,sort_keys=True,separators=(',',':'),ensure_ascii=False))

    def test_cli_compact_default_full_escape_and_output_protection(self):
        """LOOP-07 CLI-01: public retrieval defaults compact, supports full snapshots and protects input files."""
        self.api(); graph=self.graph(); graph_path=self.path/'graph.json'; packet_path=self.path/'packet.json'
        write_json(graph_path,graph)
        self.cli('context','--graph',graph_path,'--focus','billing.issue','--max-bytes','2048','--output',packet_path)
        packet=read_json(packet_path);self.assertEqual(packet['schema'],'intent-agent-context/3')
        self.assertLessEqual(packet_path.stat().st_size,2048)
        self.cli('context-check','--graph',graph_path,'--packet',packet_path)
        output=self.path/'page.json'
        self.cli('context-read','--graph',graph_path,'--packet',packet_path,'--resource','scope','--max-bytes','2048','--output',output)
        self.assertLessEqual(output.stat().st_size,2048)
        for protected in (packet_path,graph_path):
            before=protected.read_bytes()
            self.cli('context-read','--graph',graph_path,'--packet',packet_path,'--resource','scope','--output',protected,code=2)
            self.assertEqual(protected.read_bytes(),before)
        self.cli('context','--graph',graph_path,'--focus','billing.issue','--format','full','--output',self.path/'full.json')
        self.assertEqual(read_json(self.path/'full.json')['schema'],'intent-agent-context/2')

    def test_loop_compact_handoff_and_live_retrieval(self):
        """LOOP-07: compact loop handoffs keep readiness and exact target scope, with read-only live retrieval."""
        self.api()
        with patch('intent.workflow.verify',side_effect=AssertionError('retrieval must not run targets')):
            request=workflow.prepare(self.project,'Implement billing','billing',['billing.issue'],['python'],self.binary,context_format='compact',max_bytes=4096)
            direct=workflow.read_context(self.project,request,'scope',binary=self.binary)
            cursor=None;index=[]
            for _ in range(1000):
                page=workflow.read_context(self.project,request,'index',cursor=cursor,binary=self.binary)
                index.extend(page['items']);cursor=page['next_cursor']
                if cursor is None:break
                self.assertTrue(page['items'])
            else:self.fail('Live index did not terminate')
            bindings=[row for row in index if row['kind'] in ('target','binding')]
            self.assertTrue(bindings)
            self.assertEqual({row['kind'] for row in bindings},{'target','binding'})
            for row in bindings:
                cursor=None;chunks=[]
                for _ in range(1000):
                    page=workflow.read_context(self.project,request,'node:'+row['ref'],cursor=cursor,binary=self.binary)
                    chunks.append(page['text']);cursor=page['next_cursor']
                    if cursor is None:break
                    self.assertTrue(page['text'])
                else:self.fail('Live binding node did not terminate')
                self.assertEqual(json.loads(''.join(chunks))['data']['target_id'],'python')
        self.assertIn('billing.issue',direct['items'])
        self.assertEqual(request['context']['schema'],'intent-agent-context/3')
        self.assertLessEqual(len(wire(request['context'])),4096)
        self.assertFalse((self.project/'.allium-loop').exists())
        request_path=self.path/'request.json';write_json(request_path,request)
        output=self.path/'scope.json'
        self.cli('loop-read','--root',self.project,'--request',request_path,'--resource','scope','--output',output)
        self.assertIn('billing.issue',read_json(output)['items'])
        self.assertNotIn('telemetry.record',read_json(output)['items'])
        default_path=self.path/'default.json'
        self.cli('loop-prepare','--root',self.project,'--goal','Implement billing','--slug','billing','--focus','billing.issue','--target','python','--output',default_path)
        self.assertEqual(read_json(default_path)['context']['schema'],'intent-agent-context/3')
        self.cli('loop-prepare','--root',self.project,'--goal','Implement billing','--slug','billing','--focus','billing.issue','--target','python','--context-format','full','--output',self.path/'full-request.json')
        self.assertEqual(read_json(self.path/'full-request.json')['context']['schema'],'intent-agent-context/2')
        native=self.project/request['ledger'];native.parent.mkdir();native.write_text('native artifact')
        self.cli('loop-read','--root',self.project,'--request',request_path,'--resource','scope','--output',native,code=2)
        self.assertEqual(native.read_text(),'native artifact')
        self.edit('implementations/python/python_app.py','from decimal import Decimal, localcontext','from decimal import Decimal, localcontext\n# changed')
        self.cli('loop-read','--root',self.project,'--request',request_path,'--resource','scope',code=2)
        catalog=read_json(self.project/'catalog.json');catalog['refinements'][0]['obligations'].append('missing.behavior')
        write_json(self.project/'catalog.json',catalog)
        with self.assertRaises(IntentError):workflow.prepare(self.project,'Fix billing','fix-billing',['billing.refinement.issue'],['python'],self.binary,context_format='compact')

    def test_compact_readiness_blocks_source_questions_but_allows_unrelated_scope(self):
        """LOOP-06 LOOP-07: compact preparation cannot bypass canonical readiness or globally block a ready domain."""
        self.api(); source=self.project/'specs/billing/invoices.allium'
        source.write_text(source.read_text()+'\nopen question "Which issuance policy should apply?"\n')
        with patch('intent.workflow.verify',side_effect=AssertionError('readiness must not execute targets')):
            with self.assertRaisesRegex(IntentError,'incomplete_context'):
                workflow.prepare(self.project,'Review issuance','issue',['billing.module'],['python'],self.binary,context_format='compact')
            request=workflow.prepare(self.project,'Total values','total',['arithmetic.sum'],['python'],self.binary,context_format='compact')
            page=workflow.read_context(self.project,request,'scope',binary=self.binary)
        self.assertTrue(request['context']['closure']['complete'])
        self.assertIn('arithmetic.sum',page['items']);self.assertNotIn('billing.module',page['items'])
        self.assertFalse((self.project/'.allium-loop').exists())

    def test_live_reads_detect_source_and_workspace_only_changes(self):
        """LOOP-07 QUERY-02: live retrieval detects provenance-only source and workspace-guide edits independently."""
        self.api(); request=workflow.prepare(self.project,'Issue invoices','issue',['billing.issue'],['python'],self.binary,context_format='compact')
        for relative in ('specs/billing/invoices.allium','specs/billing/README.md'):
            path=self.project/relative;before=path.read_bytes()
            with self.subTest(path=relative):
                path.write_bytes(before+b'\n-- Editorial change\n')
                try:
                    with self.assertRaisesRegex(IntentError,'[Ss]tale|graph_changed'):
                        workflow.read_context(self.project,request,'scope',binary=self.binary)
                finally:path.write_bytes(before)
                self.assertIn('billing.issue',workflow.read_context(self.project,request,'scope',binary=self.binary)['items'])
