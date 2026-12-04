#!/usr/bin/env python3
"""Protocol-only test peer. Never contacts an AI service."""
import json
import pathlib
import sys
import threading

lock = threading.Lock()
turn = 0
active = {}


def emit(value):
    with lock:
        print(json.dumps(value, ensure_ascii=False), flush=True)


def finish(turn_id, text):
    if active.pop(turn_id, None) is None:
        return
    emit({'method': 'item/completed', 'params': {'item': {'id': turn_id, 'type': 'agentMessage', 'phase': 'final_answer', 'text': text}}})
    emit({'method': 'turn/completed', 'params': {'turn': {'id': turn_id, 'status': 'completed'}}})


for line in sys.stdin:
    message = json.loads(line)
    method, params = message.get('method'), message.get('params', {})
    result = {}
    if method == 'account/read':
        result = {'account': {'type': 'chatgpt', 'planType': 'protocol-test'}}
    elif method == 'model/list':
        result = {'data': [{'model': 'protocol-test', 'displayName': 'Protocol test only', 'isDefault': True}]}
    elif method == 'thread/start':
        assert params['permissions'] == 'fm27_tactical' and 'sandbox' not in params
        assert params['config']['permissions']['fm27_tactical']['filesystem'][':root'] == 'deny'
        result = {'thread': {'id': 'test-thread'}, 'activePermissionProfile':{'id':'fm27_tactical'}, 'sandbox':{'type':'readOnly','networkAccess':False}, 'runtimeWorkspaceRoots':[params['cwd']]}
    elif method == 'turn/start':
        assert params['permissions'] == 'fm27_tactical' and 'sandboxPolicy' not in params
        turn += 1
        turn_id = f'test-turn-{turn}'
        text = params['input'][0]['text']
        pathlib.Path('captured-context.txt').write_text(text)
        answer = 'TEST: shared conversation received' if 'TEST:' in text else 'TEST: first answer'
        emit({'id': message['id'], 'result': {'turn': {'id': turn_id}}})
        emit({'method': 'item/agentMessage/delta', 'params': {'itemId': turn_id, 'delta': 'TEST: working'}})
        active[turn_id] = True
        # Deterministic revocation fixture: stay active until the real client
        # sends turn/interrupt. Never use a wall-clock race to prove cancellation.
        if 'TEST_HOLD_UNTIL_INTERRUPT' in text:
            continue
        timer = threading.Timer(0.6, finish, args=(turn_id, answer))
        timer.daemon = True
        timer.start()
        continue
    elif method == 'turn/interrupt':
        turn_id = params['turnId']
        pathlib.Path('captured-interrupt.txt').write_text(turn_id)
        active.pop(turn_id, None)
        emit({'id': message['id'], 'result': {}})
        emit({'method': 'turn/completed', 'params': {'turn': {'id': turn_id, 'status': 'interrupted'}}})
        continue
    if 'id' in message:
        emit({'id': message['id'], 'result': result})
