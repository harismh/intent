"""Portable black-box tests derived from delivery.allium; no implementation imports."""
import base64
import copy
import hashlib
import json
import os
from pathlib import Path
import random
import select
import subprocess
import tempfile
import time
import unittest

ROOT = Path(__file__).resolve().parents[1]
AUTH = dict(adopt=False, merge=False, deploy=False, external_actions=False)
QUERY = ('graph_fingerprint', 'basis_id', 'purpose', 'focus', 'max_definitions')

def canonical(v, ascii=True):
    return json.dumps(v, sort_keys=True, separators=(',', ':'), ensure_ascii=ascii)

def digest(v):
    return hashlib.sha256(canonical(v).encode()).hexdigest()

def seal(v):
    v = {k: x for k, x in v.items() if k != 'id'}
    return {**v, 'id': digest(v)}

def wire(v):
    return (json.dumps(v, sort_keys=True, indent=2, ensure_ascii=True)+'\n').encode()

def cursor(q, resource, offset):
    return base64.urlsafe_b64encode(canonical(seal(dict(query_id=q,resource=resource,offset=offset)),False).encode()).decode().rstrip('=')

def node(i, kind='source', data=None):
    return dict(id=i, kind=kind, provenance='authored', data=data if data is not None else {'path':i})

def selection(nodes=None, **changes):
    v = dict(schema='intent-selected-context/1', graph_fingerprint='a'*64, basis_id=None,
             purpose='design', focus=['demo.focus'], max_definitions=None, scope=['demo.focus'],
             nodes=nodes if nodes is not None else [node('focus', 'definition', {'intent_id':'demo.focus','body':{'kind':'rule'}})],
             edges=[], complete=True, frontier=[])
    v.update(changes)
    return seal(v)

class Engine:
    def __init__(self, command):
        self.stderr = tempfile.TemporaryFile()
        self.p = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.stderr, bufsize=0)
        self.buffer = b''
        os.set_blocking(self.p.stdin.fileno(),False)
    def raw(self, raw):
        deadline=time.monotonic()+20
        data=raw+b'\n';sent=0
        while sent<len(data):
            remaining=deadline-time.monotonic()
            if remaining<=0 or not select.select([],[self.p.stdin],[],remaining)[1]:
                self.p.kill();self.p.wait(timeout=2)
                raise AssertionError('native request write timed out')
            sent+=os.write(self.p.stdin.fileno(),data[sent:sent+32768])
        while b'\n' not in self.buffer:
            remaining=deadline-time.monotonic()
            if remaining<=0 or not select.select([self.p.stdout],[],[],remaining)[0]:
                self.p.kill();self.p.wait(timeout=2)
                raise AssertionError('native complete response timed out')
            chunk=os.read(self.p.stdout.fileno(),65536)
            if not chunk:
                self.stderr.seek(0)
                raise AssertionError('native stdout closed: '+self.stderr.read(4096).decode(errors='replace'))
            self.buffer+=chunk
        line,self.buffer=self.buffer.split(b'\n',1)
        return json.loads(line)
    def call(self, **v):return self.raw(canonical(v).encode())
    def close(self):
        if self.p.poll() is None:
            self.p.stdin.close()
            try:self.p.wait(timeout=2)
            except subprocess.TimeoutExpired:self.p.kill();self.p.wait(timeout=2)
        self.p.stdout.close();self.stderr.close()

class ContractTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.engine = Engine(json.loads(os.environ['RETRIEVAL_COMMAND']))
    @classmethod
    def tearDownClass(cls):cls.engine.close()
    def call(self, **v):return self.engine.call(**v)
    def ok(self, **v):
        result=self.call(**v);self.assertNotIn('error',result);return result
    def error(self, code=None, **v):
        r=self.call(**v);self.assertEqual(set(r),{'error'});self.assertIsInstance(r['error']['message'],str)
        if code:self.assertEqual(r['error']['code'],code)
        return r
    def prepare(self,s=None,b=4096):
        s=selection() if s is None else s
        p=self.ok(op='prepare',selection=s,max_bytes=b)
        for key in QUERY:self.assertEqual(p[key],s[key])
        self.assertEqual(p['max_bytes'],b);self.assertEqual(p['query_id'],digest({k:s[k] for k in QUERY}))
        self.assertEqual(p,seal(p));self.assertLessEqual(len(wire(p)),b)
        return p
    def page(self,s,p,r,cur=None,b=2048):
        page=self.ok(op='read',selection=s,packet=p,resource=r,cursor=cur,max_bytes=b)
        self.assertEqual(set(page),{'schema','packet_id','query_id','graph_fingerprint','resource','max_bytes','encoding','offset','total','next_cursor','id','text' if r.startswith('node:') else 'items'})
        self.assertEqual(page['schema'],'intent-context-page/1'); self.assertEqual(page['packet_id'],p['id'])
        self.assertEqual(page['query_id'],p['query_id']);self.assertEqual(page['graph_fingerprint'],s['graph_fingerprint'])
        self.assertEqual(page['resource'],r);self.assertEqual(page['max_bytes'],b)
        self.assertEqual(page,seal(page));self.assertLessEqual(len(wire(page)),b)
        self.assertEqual(page['encoding'],'json-text' if r.startswith('node:') else 'json-items')
        return page
    def drain(self,s,p,r,b=2048):
        result='' if r.startswith('node:') else [];cur=None;seen=set();offset=0
        for _ in range(5000):
            page=self.page(s,p,r,cur,b);self.assertEqual(page['offset'],offset)
            part=page['text' if isinstance(result,str) else 'items'];result+=part;offset+=len(part)
            if page['next_cursor'] is None:
                self.assertEqual(offset,page['total']);return result
            self.assertGreater(len(part),0);self.assertNotIn(page['next_cursor'],seen)
            self.assertEqual(page['next_cursor'],cursor(p['query_id'],r,offset))
            seen.add(page['next_cursor']);cur=page['next_cursor']
        self.fail('pagination failed to terminate')

    def test_encoding_vectors(self):
        # Fixed literal bytes validate the test helper independently of either target.
        obj={'𐀀':'😀','\ue000':'\x7f','a':'"\\\b\f\n\r\t\x00/<> &\u2028'}
        expected='{"a":"\\"\\\\\\b\\f\\n\\r\\t\\u0000/<> &\\u2028","\\ue000":"\\u007f","\\ud800\\udc00":"\\ud83d\\ude00"}'
        self.assertEqual(canonical(obj),expected)
        self.assertEqual(digest({}),'44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a')
        self.assertEqual(wire({'a':[1,{}]}),b'{\n  "a": [\n    1,\n    {}\n  ]\n}\n')
        n=node('unicode',data=obj);s=selection([n]);p=self.prepare(s)
        desc=p['index']['items'][0];self.assertEqual(desc['bytes'],len(canonical(n,False).encode()))
        self.assertEqual(self.drain(s,p,'node:unicode'),canonical(n,False))
        self.assertEqual(p['query_id'],digest({k:s[k] for k in QUERY}));self.assertEqual(p,seal(p))
        def reordered(v):
            if isinstance(v,dict):return {k:reordered(x) for k,x in reversed(list(v.items()))}
            if isinstance(v,list):return [reordered(x) for x in v]
            return v
        equivalent=json.dumps({'max_bytes':4096,'selection':reordered(s),'op':'prepare'},ensure_ascii=False).encode('utf-8')
        self.assertEqual(self.engine.raw(equivalent),p)

    def test_initial_packet_and_order(self):
        ns=[node('z'),node('focus','definition',{'intent_id':'demo.focus','body':{'kind':'rule'}}),
            node('other','definition',{'intent_id':'demo.other','body':{'kind':'entity'}}),node('a','observation',{'record':{'subject_id':'subject'}})]
        s=selection(ns);p=self.prepare(s)
        self.assertEqual(set(p),{'schema',*QUERY,'max_bytes','query_id','closure','authority','index','id'})
        self.assertEqual(p['schema'],'intent-agent-context/3');self.assertEqual(p['authority'],AUTH)
        self.assertEqual(p['closure'],dict(complete=True,scope_count=1,node_count=4,edge_count=0,frontier_count=0,frontier_reasons={}))
        self.assertEqual([d['ref'] for d in p['index']['items']],['focus','other','a','z'])
        self.assertEqual([d['label'] for d in p['index']['items']],['rule demo.focus','entity demo.other','subject','z'])
        for d in p['index']['items']:
            self.assertEqual(set(d),{'ref','kind','provenance','label','label_truncated','bytes'})
            self.assertFalse(d['label_truncated']);self.assertEqual(d['provenance'],'authored')
        self.assertIsNone(p['index']['next_cursor']);self.assertEqual(p['index']['offset'],0)
        self.assertEqual(p,self.prepare(s));self.assertLessEqual(len(wire(p)),4096)

    def test_label_fallback_and_scalar_truncation(self):
        n=node('long',data={'intent_id':'','goal_id':'😀'*161,'target_id':'wrong'});s=selection([n]);p=self.prepare(s)
        d=p['index']['items'][0];self.assertEqual(d['label'],'😀'*160);self.assertTrue(d['label_truncated'])
        n=node('exact',data={'path':'😀'*160});p=self.prepare(selection([n]))
        self.assertEqual(p['index']['items'][0]['label'],'😀'*160);self.assertFalse(p['index']['items'][0]['label_truncated'])
        n=node('prefixed','definition',{'intent_id':'😀'*159,'body':{'kind':'rule'}});p=self.prepare(selection([n]))
        self.assertEqual(p['index']['items'][0]['label'],'rule '+'😀'*155);self.assertTrue(p['index']['items'][0]['label_truncated'])
        for data,expected in [({'target_id':'t','path':'p'},'t'),({'path':'p'},'p'),({'record':{'subject_id':'s'}},'s'),({},'source')]:
            p=self.prepare(selection([node('id',data=data)]));self.assertEqual(p['index']['items'][0]['label'],expected)

    def test_bounds_and_defaults(self):
        s=selection()
        self.assertEqual(self.ok(op='prepare',selection=s)['max_bytes'],16384)
        for b in [2048,1048576]:self.prepare(s,b)
        for b in [2047,1048577,-1,True,False,'2048',None]:
            self.error('invalid_input',op='prepare',selection=s,max_bytes=b)
            self.error('invalid_input',op='read',selection=s,packet=self.prepare(s),resource='scope',max_bytes=b)

    def test_large_index_maximal_prefix(self):
        s=selection([node(str(i).zfill(4),data={'path':'λ'*30}) for i in range(160)])
        p=self.prepare(s,2048);self.assertFalse(p['index']['items']==[]);self.assertIsNotNone(p['index']['next_cursor'])
        allitems=self.drain(s,p,'index');self.assertEqual([x['ref'] for x in allitems],[str(i).zfill(4) for i in range(160)])
        self.assertEqual(p['index']['items'],allitems[:len(p['index']['items'])])
        k=len(p['index']['items']);q=copy.deepcopy(p);q['index']['items']=allitems[:k+1];q['index']['next_cursor']=cursor(p['query_id'],'index',k+1)
        self.assertGreater(len(wire(seal(q))),2048)
        first=self.page(s,p,'index');k=len(first['items']);q=copy.deepcopy(first);q['items']=allitems[:k+1];q['next_cursor']=cursor(p['query_id'],'index',k+1)
        self.assertGreater(len(wire(seal(q))),2048)
        cont=self.page(s,p,'index',first['next_cursor'],4096);self.assertEqual(cont['offset'],len(first['items']))
        self.assertEqual(cont['items'],allitems[cont['offset']:cont['offset']+len(cont['items'])])

    def test_lossless_unicode_nodes_and_paths(self):
        text=('😀é\u0301\n\t"\\\u2028\x00'*300)
        n=node('large',data={'path':'/this/path/must/not/be/opened','text':text,'min':-9007199254740991,'max':9007199254740991})
        s=selection([n]);p=self.prepare(s)
        original=canonical(n,False);self.assertEqual(self.drain(s,p,'node:large'),original)
        first=self.page(s,p,'node:large');end=len(first['text']);q=copy.deepcopy(first)
        q['text']=original[:end+1];q['next_cursor']=cursor(p['query_id'],'node:large',end+1)
        self.assertGreater(len(wire(seal(q))),2048)

    def test_exact_lists_empty_and_frontier(self):
        edges=[{'from':'same','to':'same','context':'candidate','relation':'contains'}, {'from':'same','to':'same','context':'accepted','relation':'contains'}]
        fs=[{'reason':'unresolved-meaning','node':'same'},{'reason':'definition-budget','node':'same'},{'reason':'unresolved-meaning','node':'other'}]
        s=selection([node('same')],scope=['a','b'],edges=edges,frontier=fs,complete=False);p=self.prepare(s)
        self.assertEqual(p['closure']['frontier_reasons'],{'unresolved-meaning':2,'definition-budget':1})
        self.assertFalse(p['closure']['complete']);self.assertEqual(p['index']['total'],1)
        for r,v in [('edges',edges),('scope',['a','b']),('frontier',fs)]:self.assertEqual(self.drain(s,p,r),v)
        c=self.ok(op='check',selection=s,packet=p);self.assertEqual(c['status'],'stale');self.assertEqual(c['reasons'],['incomplete_context'])
        s=selection([],scope=[]);p=self.prepare(s);self.assertEqual(p['index'],dict(items=[],offset=0,total=0,next_cursor=None))
        for r in ('index','scope','edges','frontier'):self.assertEqual(self.drain(s,p,r),[])

    def test_revision_ids_distinct(self):
        ns=[node('rev-b','definition',{'intent_id':'demo.focus','body':{'kind':'rule'}}),node('rev-a','definition',{'intent_id':'demo.focus','body':{'kind':'rule'}})]
        s=selection(ns);p=self.prepare(s);self.assertEqual([d['ref'] for d in p['index']['items']],['rev-a','rev-b'])
        for n in ns:self.assertEqual(json.loads(self.drain(s,p,'node:'+n['id'])),n)

    def test_cursor_rejections_and_replay(self):
        s=selection(scope=['a','b','c']);p=self.prepare(s);r='scope';valid=cursor(p['query_id'],r,1)
        a=self.page(s,p,r,valid);self.assertEqual(a['items'],['b','c']);self.assertEqual(a,self.page(s,p,r,valid))
        bad=['','%',valid+'=',valid[:-1],cursor('b'*64,r,1),cursor(p['query_id'],'edges',1)]
        bad += [cursor(p['query_id'],r,x) for x in [-1,True,False,3,4,'1',None]]
        bad += ['A'*16385]
        decoded=json.loads(base64.urlsafe_b64decode(valid+'='*(-len(valid)%4)))
        for noncanonical in [json.dumps(decoded),canonical(seal({**decoded,'extra':1}),False)]:
            bad.append(base64.urlsafe_b64encode(noncanonical.encode()).decode().rstrip('='))
        changed=json.loads(base64.urlsafe_b64decode(valid+'='*(-len(valid)%4)));changed['offset']=2
        bad.append(base64.urlsafe_b64encode(canonical(changed).encode()).decode().rstrip('='))
        for c in bad:self.error('invalid_cursor',op='read',selection=s,packet=p,resource=r,cursor=c)
        for key,val in [('purpose','implementation'),('focus',['another']),('max_definitions',1)]:
            other=seal({**s,key:val});q=self.prepare(other)
            self.error('invalid_cursor',op='read',selection=other,packet=q,resource=r,cursor=valid)
        # A delivery budget change preserves query/cursor identity.
        q=self.prepare(s,2048);self.assertEqual(q['query_id'],p['query_id']);self.page(s,q,r,valid,8192)

    def test_freshness(self):
        s=selection();p=self.prepare(s);c=self.ok(op='check',selection=s,packet=p)
        self.assertEqual(c,dict(schema='intent-context-check/1',packet_id=p['id'],status='current',reasons=[],authority='read-only-preflight; adoption must recheck the live registry'))
        for changes,reasons in [({'graph_fingerprint':'b'*64},['graph_changed']),({'basis_id':'c'*40},['accepted_basis_changed']),({'basis_id':'c'*64,'graph_fingerprint':'b'*64},['accepted_basis_changed','graph_changed'])]:
            current=seal({**s,**changes});c=self.ok(op='check',selection=current,packet=p);self.assertEqual(c['reasons'],reasons)
            self.error('stale_context',op='read',selection=current,packet=p,resource='scope')
        s=selection(frontier=[{'reason':'unresolved-reference'}],complete=False);p=self.prepare(s)
        self.assertEqual(self.ok(op='check',selection=seal({**s,'graph_fingerprint':'f'*64,'basis_id':'b'*40}),packet=p)['reasons'],['accepted_basis_changed','graph_changed','incomplete_context'])

    def test_resealed_packet_tampering(self):
        s=selection();p=self.prepare(s)
        variations=[]
        for f,v in [('authority',{**AUTH,'adopt':True}),('extra',False),('focus',['x']),('query_id','b'*64),('max_bytes',2047)]:variations.append(seal({**p,f:v}))
        q=copy.deepcopy(p);q['index']['items']=[];variations.append(seal(q))
        q=copy.deepcopy(p);q['closure']['node_count']=0;q['index']['total']=0;variations.append(seal(q))
        q=copy.deepcopy(p);q['index']['items'][0]['label']='lie';variations.append(seal(q))
        q=copy.deepcopy(p);q['purpose']='history';q['query_id']=digest({k:q[k] for k in QUERY});variations.append(seal(q))
        for q in variations:
            for op in ('read','check'):
                self.error('invalid_packet',op=op,selection=s,packet=q,**({'resource':'index'} if op=='read' else {}))
        altered=seal({**s,'nodes':[node('different')]})
        self.error('invalid_packet',op='read',selection=altered,packet=p,resource='index')
        stale=seal({**s,'graph_fingerprint':'b'*64})
        self.error('invalid_packet',op='check',selection=stale,packet=variations[0])

    def test_stale_packet_still_validated(self):
        s=selection(basis_id='c'*40,purpose='history',focus=['a','z'],max_definitions=2)
        p=self.prepare(s);current=seal({**s,'graph_fingerprint':'b'*64})
        variants=[]
        for key,value in [('complete',True),('scope_count',True),('node_count',-1),('frontier_count',2),('frontier_reasons',{'bad':0})]:
            q=copy.deepcopy(p);q['closure'][key]=value
            if key=='complete':q['closure']['complete']='true'
            variants.append(seal(q))
        for key,value in [('offset',True),('total',True),('items','not-list'),('next_cursor',0)]:
            q=copy.deepcopy(p);q['index'][key]=value;variants.append(seal(q))
        q=copy.deepcopy(p);q['index']['items'][0]['label']='x'*5000;variants.append(seal(q))
        for key,value in [('purpose',1),('focus',['z','a']),('max_definitions',True),('basis_id','bad')]:
            q=copy.deepcopy(p);q[key]=value;q['query_id']=digest({k:q[k] for k in QUERY});variants.append(seal(q))
        for q in variants:
            self.error('invalid_packet',op='check',selection=current,packet=q)
            self.error('invalid_packet',op='read',selection=current,packet=q,resource='scope')

    def test_terminal_page_can_fit_when_prefix_does_not(self):
        s=selection(edges=[{'padding':''},{}]);p=self.prepare(s)
        def page(items,next_cursor):
            return seal(dict(schema='intent-context-page/1',packet_id=p['id'],query_id=p['query_id'],graph_fingerprint=s['graph_fingerprint'],resource='edges',max_bytes=2048,encoding='json-items',offset=0,total=2,items=items,next_cursor=next_cursor))
        padding=2048-len(wire(page(s['edges'],None)))
        s=seal({**s,'edges':[{'padding':'x'*padding},{}]});p=self.prepare(s)
        terminal=page(s['edges'],None);prefix=page(s['edges'][:1],cursor(p['query_id'],'edges',1))
        self.assertEqual(len(wire(terminal)),2048);self.assertGreater(len(wire(prefix)),2048)
        self.assertEqual(self.page(s,p,'edges'),terminal)

    def test_selected_scope_only(self):
        s=selection();p=self.prepare(s)
        for r in ['node:absent','/tmp/secret','graph','node:']:
            self.error('unknown_resource',op='read',selection=s,packet=p,resource=r)

    def test_selection_validation(self):
        s=selection()
        for f,v in [('id','b'*64),('schema','bad'),('extra',1),('graph_fingerprint','x'),('basis_id','xyz'),('purpose','other'),('focus',[]),('focus',['b','a']),('focus',['a','a']),('scope',['b','a']),('max_definitions',True),('max_definitions',0),('complete',False),('complete',1),('scope',['a','a']),('nodes',[node('x'),node('x')]),('edges',['x']),('frontier',[{}]),('nodes',[node('d','definition',{})])]:
            bad={**s,f:v};bad=bad if f=='id' else seal(bad)
            self.error('invalid_selection',op='prepare',selection=bad)
        for n in [{**node('x'),'extra':1},{k:v for k,v in node('x').items() if k!='kind'},node('x',kind=''),{**node('x'),'provenance':''},node('x',data=[]),node('x','definition',{'intent_id':True,'body':{'kind':'rule'}})]:
            self.error('invalid_selection',op='prepare',selection=selection([n]))

    def test_node_id_profile_boundaries(self):
        for identity in ['x'*128,'😀'*128]:
            s=selection([node(identity)]);p=self.prepare(s,16384)
            self.assertEqual(json.loads(self.drain(s,p,'node:'+identity,16384)),s['nodes'][0])
        for identity in ['', 'x'*129, '😀'*129]:
            self.error('invalid_selection',op='prepare',selection=selection([node(identity)]))

    def test_invalid_transport_and_recovery(self):
        for raw in [b'not-json',b'{"op":"prepare","op":"check"}',b'[]',b'null',b'{"op":"wat"}',b'{"op":"prepare","selection":{},"max_bytes":2048.0}',b'{"op":"prepare","selection":{},"max_bytes":2e3}',b'{"op":"prepare","selection":{"x":"\\ud800"}}',b'{"op":"prepare","selection":{"x":"\xff"}}',b'{"op":"prepare","selection":{"x":1,"x":2}}']:
            res=self.engine.raw(raw);self.assertEqual(res['error']['code'],'invalid_input')
            self.prepare()
        s=selection()
        for n in [9007199254740992,-9007199254740992]:
            self.error('invalid_input',op='prepare',selection=seal({**s,'nodes':[node('n',data={'n':n})]}))
        self.error('invalid_input',op='prepare',selection=s,unexpected=True)
        self.error('invalid_input',op='read',selection=s,packet=self.prepare(s))
        # Negative zero is a valid integer spelling and normalizes to zero.
        raw=canonical(dict(op='prepare',selection=selection([node('zero',data={'n':0})]))).replace('"n":0','"n":-0').encode()
        p=self.engine.raw(raw);self.assertNotIn('error',p)

    def test_nesting_profile_boundary(self):
        value=0
        for _ in range(59):value=[value]
        s=selection([node('depth',data={'deep':value})]);p=self.prepare(s)
        self.assertEqual(json.loads(self.drain(s,p,'node:depth')),s['nodes'][0])
        value=[value]
        self.error('invalid_input',op='prepare',selection=selection([node('depth',data={'deep':value})]))

    def test_oversized_entries_and_envelope(self):
        edges=[{'short':'ok'},{'large':'x'*6000}];s=selection(edges=edges);p=self.prepare(s)
        first=self.page(s,p,'edges');self.assertEqual(first['items'],edges[:1]);self.assertIsNotNone(first['next_cursor'])
        self.error('budget_too_small',op='read',selection=s,packet=p,resource='edges',cursor=first['next_cursor'],max_bytes=2048)
        self.assertEqual(self.page(s,p,'edges',first['next_cursor'],16384)['items'],edges[1:])
        s=selection(focus=['x'*3000]);self.error('budget_too_small',op='prepare',selection=s,max_bytes=2048)
        self.prepare(s,16384)

    def test_seeded_budget_matrix(self):
        rng=random.Random(24092026)
        for i in range(16):
            text=''.join(rng.choice(['x','é','😀','\n','"']) for _ in range(rng.randrange(50,1800)))
            n=node('random',data={'text':text});s=selection([n],purpose=rng.choice(['design','implementation','policy','impact','history']),max_definitions=rng.choice([None,1,20]));b=rng.choice([2048,2500,4096,8192])
            p=self.prepare(s,b);self.assertEqual(self.drain(s,p,'node:random',b),canonical(n,False))

if __name__=='__main__':unittest.main(verbosity=2)
