#!/usr/bin/env python3
import subprocess
import re
import sys
import signal

def main():
    print("Running OSComp tests (make run)...")
    print("This will execute all test binaries found on sdcard.img")
    print("Press Ctrl+C to stop early.\n")

    # Command to run
    cmd = ["make", "run"]

    # Pattern to match test start and process exit
    # Example output:
    # ========== START test_brk ==========
    # [ INFO ] Process exiting with code 0
    start_pattern = re.compile(r"========== START (.+) ==========")
    exit_pattern = re.compile(r"\[.*INFO.*\] Process exiting with code (\d+)")

    tests = {}
    current_test = None
    
    try:
        process = subprocess.Popen(
            cmd, 
            stdout=subprocess.PIPE, 
            stderr=subprocess.STDOUT, 
            text=True, 
            cwd="/workspace/rspinos"
        )
        
        # We need to read line by line while buffering logic
        for line in process.stdout:
            print(line, end='') # Echo to stdout
            
            # Check for test start
            match_start = start_pattern.search(line)
            if match_start:
                current_test = match_start.group(1)
                tests[current_test] = "RUNNING"
                
            # Check for exit code
            # Note: This logic assumes single core/sequential test execution or identifiable output
            # Since our kernel runs scheduler, output might be interleaved if we had multiple cores,
            # but currently we see sequential START...EXIT in logs.
            match_exit = exit_pattern.search(line)
            if match_exit and current_test:
                code = int(match_exit.group(1))
                if code == 0:
                    tests[current_test] = "PASS"
                else:
                    tests[current_test] = f"FAIL (Code {code})"
                current_test = None

        process.wait()

    except KeyboardInterrupt:
        print("\nStopping...")
        if process:
            process.terminate()
    
    print("\n" + "="*30)
    print("TEST SUMMARY")
    print("="*30)
    
    passed = 0
    failed = 0
    
    for name, status in tests.items():
        print(f"{name:<20} : {status}")
        if status == "PASS":
            passed += 1
        else:
            failed += 1
            
    print("-" * 30)
    print(f"Total: {len(tests)}, Passed: {passed}, Failed: {failed}")
    
    if len(tests) == 0:
        print("\nWARNING: No tests detected. Check if sdcard.img is valid/populated.")
        print("Note: 'make sdcard' creates an EMPTY image. Do not run it if you rely on pre-populated tests.")

if __name__ == "__main__":
    main()
