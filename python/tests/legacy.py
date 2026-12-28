"""Compare immutable Python captures while checking deliberate report additions."""
import copy
import re


_LATEX_NUMBER = re.compile(r"-?(?:\d+(?:\.\d+)?(?: \\times 10\^\{-?\d+\})?|10\^\{-?\d+\}|\\infty)|\\mathrm\{NaN\}")


_NAMESPACE_QUALIFIER = {
    'nested': [],
    'qualifier': 'BQB_IS',
    'resources': ['https://identifiers.org/uniprot/P03023'],
}


def _literal_initial_value(row):
    return (
        row['origin'] == 'initial_value'
        and len(row['lines']) == 1
        and _LATEX_NUMBER.fullmatch(row['lines'][0]) is not None
    )


def legacy_report(value, expected):
    """Keep original fields checked without inventing snapshots from the new engine."""
    value = copy.deepcopy(value)
    def project(actual, previous):
        if isinstance(actual, list):
            for item, old in zip(actual, previous if isinstance(previous, list) else []):
                project(item, old)
        elif isinstance(actual, dict) and isinstance(previous, dict):
            system = actual.get('odeSystem')
            if system and previous.get('odeSystem') is None and str(previous.get('odeError')).startswith("The math 'delay("):
                assert actual['odeError'] is None
                assert any(item['kind'] == 'delay' for item in system['exportWarnings'])
                assert 'operatorname{delay}' in json_text(system)
                actual['odeSystem'] = None
                actual['odeError'] = previous['odeError']
            elif system and previous.get('odeSystem') and 'exportWarnings' not in previous['odeSystem']:
                system.pop('algebraic', None)
                system.pop('expansionPlan', None)
                system['initial'] = [row for row in system['initial'] if not _literal_initial_value(row)]
                system['unsupported'] = [item for item in system['unsupported'] if item['kind'] != 'algebraic variable matching'] + system.pop('exportWarnings', [])
                if sorted(system['unsupported'], key=json_text) == sorted(previous['odeSystem']['unsupported'], key=json_text):
                    system['unsupported'] = previous['odeSystem']['unsupported']
            if actual.get('id') == 'alternate_prefix' and previous.get('cvterms') == []:
                # sbmlsim-core 0.102.0 reads a BioModels qualifier by its namespace URI, so
                # `bio:is` is the term `bqbiol:is` is; libSBML compares the prefix and drops it.
                assert actual['cvterms'] == [_NAMESPACE_QUALIFIER]
                actual['cvterms'] = []
            if 'conversions' in actual and 'conversions' not in previous:
                for location, conversion in actual.pop('conversions').items():
                    assert conversion['sourceFormat'] == 'CellML'
                    assert isinstance(actual['reports'][location]['report']['models'], list)
                    if location not in previous.get('reports', {}):
                        actual['reports'].pop(location)
            for key, item in actual.items():
                if key in previous:
                    project(item, previous[key])
    project(value, expected)
    return value


def json_text(value):
    """Stable ordering for a historical list of diagnostics."""
    import json
    return json.dumps(value, sort_keys=True)
