import argparse
import sys


def main(argv=None):
    p = argparse.ArgumentParser(prog="driftmoss_eval")
    sub = p.add_subparsers(dest="cmd", required=True)
    run = sub.add_parser("run", help="run the coding agent on replay cases")
    run.add_argument("--agent", choices=["a", "b"], required=True)
    run.add_argument("--condition", choices=["off", "memory"], required=True)
    run.add_argument("--case")
    run.add_argument("--repeat", type=int, default=1)
    run.add_argument("--auth", choices=["api", "subscription"], default="api")
    ext = sub.add_parser("extract", help="extract memory records (paid)")
    ext.add_argument("--provider", required=True)
    ext.add_argument("--model", required=True)
    ext.add_argument("--case")
    jd = sub.add_parser("judge", help="grade rubric outputs (paid)")
    jd.add_argument("--provider", required=True)
    jd.add_argument("--model", required=True)
    jd.add_argument("--run-dir", required=True)
    args = p.parse_args(argv)
    print(f"driftmoss_eval {args.cmd}: not implemented in this snapshot", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main())
